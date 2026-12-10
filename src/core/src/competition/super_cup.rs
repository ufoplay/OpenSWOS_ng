//! A world's Super Cups (upstream src/world_supercup.c: a port of the SWOS 96/97 Mod's
//! tools/gplay.c `sc_*` and `usc_*`, MIT, Davide Lorigliola). A national Super Cup is one match
//! on neutral ground or a final four (two semi-finals and a final) between last season's clubs
//! its rules name; the UEFA Super Cup is last season's European holders'. At its week the career
//! club's tie is built in the play-offs' slot, the UEFA Super Cup's first. A Super Cup the career
//! club is not in is neither played nor simulated, nor is a summer one in the world's first
//! season (whose entrants the game does not have); the others of the first season are played by
//! their real entrants. A final four's other semi-final is decided as the career club's is built,
//! and its final, the same way, when the career club lost its semi-final: the better placed of
//! last season wins 3 in 5.
//!
//! The entrants come from the season end, kept with the career ([`entrants`]): each league's top
//! division's final order and its national cup's winner and finalist, the European cups'
//! holders, and the league's stage titles (the SEASON WINNERS page's). The career club's tie and
//! what the career asks of it: [`step`], [`slots`].

mod entrants;
mod slots;
mod step;

use openswos_world_rules_resource::{
    Club, SuperCup as SuperCupData, SuperCupLeague, SuperCups as SuperCupsData,
};

pub use self::slots::LoadedSlot;
use crate::competition::slot_cup::{ONE_MATCH_PENALTIES, SlotCup};

/// The Super Cups a career keeps the season end's clubs of (`WORLD_SUPERCUPS_MAX`).
pub const MAX: usize = 16;

/// The top division's places a season end keeps (`WORLD_SUPERCUP_TABLE`).
pub const TABLE: usize = 24;

/// The European cups whose holders a season end keeps: the Champions, the Europa and the
/// Conference League.
pub const HOLDERS: usize = 3;

/// A kept club of none (`0xFFFF`).
pub const NONE: u16 = 0xFFFF;

/// The Mod's season byte in the world's first season (`GP_SEAS`: 126 plus the seasons ended),
/// its decisions' seeds'.
const MOD_FIRST_SEASON: u32 = 126;

/// A decision's seed's step per season (`gp_seas() * 7919`).
const SEED_STEP: u32 = 7919;

/// A tie's round rule of one match, extra time, then penalties (`0x14`).
const ONE_MATCH_EXTRA_TIME: u8 = 0x14;

/// The country before the record's name: none, its names carry it (`teamNumber` -1).
const NO_COUNTRY: i8 = -1;

/// A tie's clubs: a final four's semi-finals are its first two's and its last two's.
const PAIR: usize = 2;

/// What a season end leaves for a Super Cup's next season (`WorldSuperCupKept`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeptClubs {
    /// The season end its table is of: the seasons ended then plus 1, 0 none (`season`).
    pub season: u8,
    /// The top division's clubs kept (`n`).
    pub clubs: u8,
    /// Its final order, team words, [`NONE`] past its clubs (`table`).
    pub table: [u16; TABLE],
    /// The season end its national cup's clubs are of (`cupSeason`).
    pub cup_season: u8,
    /// The national cup's winner and finalist, [`NONE`] none (`cup`).
    pub cup: [u16; 2],
}

/// Which Super Cup a tie is of (`built`, `last`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TieKind {
    /// The career club's league's (1).
    National,
    /// The UEFA Super Cup (2).
    Uefa,
}

/// See [`TieKind`].
const KIND_NATIONAL: u8 = 1;

/// See [`TieKind`].
const KIND_UEFA: u8 = 2;

impl TryFrom<u8> for TieKind {
    type Error = u8;

    fn try_from(code: u8) -> Result<Self, u8> {
        match code {
            KIND_NATIONAL => Ok(Self::National),
            KIND_UEFA => Ok(Self::Uefa),
            other => Err(other),
        }
    }
}

impl From<TieKind> for u8 {
    fn from(kind: TieKind) -> Self {
        match kind {
            TieKind::National => KIND_NATIONAL,
            TieKind::Uefa => KIND_UEFA,
        }
    }
}

/// Where this season's national Super Cup is (`round`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NationalRound {
    /// Its one match built, or nothing (0).
    #[default]
    Open,
    /// A final four's: the career club's semi-final built (1).
    SemiFinal,
    /// Its semi-final won: its final due (2).
    FinalDue,
    /// Done (3).
    Done,
}

/// See [`NationalRound`].
const ROUND_OPEN: u8 = 0;

/// See [`NationalRound`].
const ROUND_SEMI_FINAL: u8 = 1;

/// See [`NationalRound`].
const ROUND_FINAL_DUE: u8 = 2;

/// See [`NationalRound`].
const ROUND_DONE: u8 = 3;

impl TryFrom<u8> for NationalRound {
    type Error = u8;

    fn try_from(code: u8) -> Result<Self, u8> {
        match code {
            ROUND_OPEN => Ok(Self::Open),
            ROUND_SEMI_FINAL => Ok(Self::SemiFinal),
            ROUND_FINAL_DUE => Ok(Self::FinalDue),
            ROUND_DONE => Ok(Self::Done),
            other => Err(other),
        }
    }
}

impl From<NationalRound> for u8 {
    fn from(round: NationalRound) -> Self {
        match round {
            NationalRound::Open => ROUND_OPEN,
            NationalRound::SemiFinal => ROUND_SEMI_FINAL,
            NationalRound::FinalDue => ROUND_FINAL_DUE,
            NationalRound::Done => ROUND_DONE,
        }
    }
}

/// Where this season's UEFA Super Cup is (`uState`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum UefaRound {
    /// Not handled (0).
    #[default]
    Open,
    /// The career club's tie built (1).
    Built,
    /// Done, or not the career club's (3).
    Done,
}

/// See [`UefaRound`].
const UEFA_OPEN: u8 = 0;

/// See [`UefaRound`].
const UEFA_BUILT: u8 = 1;

/// See [`UefaRound`].
const UEFA_DONE: u8 = 3;

impl TryFrom<u8> for UefaRound {
    type Error = u8;

    fn try_from(code: u8) -> Result<Self, u8> {
        match code {
            UEFA_OPEN => Ok(Self::Open),
            UEFA_BUILT => Ok(Self::Built),
            UEFA_DONE => Ok(Self::Done),
            other => Err(other),
        }
    }
}

impl From<UefaRound> for u8 {
    fn from(round: UefaRound) -> Self {
        match round {
            UefaRound::Open => UEFA_OPEN,
            UefaRound::Built => UEFA_BUILT,
            UefaRound::Done => UEFA_DONE,
        }
    }
}

/// The Super Cups' state, the career's (`WorldSuperCupState`, `g_worldSuperCup`; the save's
/// `world_supercup`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SuperCupState {
    /// What the season end left for each Super Cup, by its index (`kept`).
    pub kept: [KeptClubs; MAX],
    /// The season end the European holders are of, 0 none (`holdSeason`).
    pub holders_season: u8,
    /// The Champions, Europa and Conference League's holders, [`NONE`] none (`hold`).
    pub holders: [u16; HOLDERS],
    /// The season this season's national Super Cup is handled in: the seasons ended plus 1, 0
    /// none (`season`).
    pub season: u8,
    /// Its index (`entry`).
    pub entry: u8,
    /// Where it is (`round`).
    pub round: NationalRound,
    /// The career club won it (`won`).
    pub won: bool,
    /// A final four's other semi-final's winner, 0 none (`other`).
    pub other: u16,
    /// Its winner, 0 not known (`winner`).
    pub winner: u16,
    /// The season this season's UEFA Super Cup is handled in (`uSeason`).
    pub uefa_season: u8,
    /// Where it is (`uState`).
    pub uefa_round: UefaRound,
    /// The career club won it (`uWon`).
    pub uefa_won: bool,
    /// Its winner, 0 not known (`uWinner`).
    pub uefa_winner: u16,
    /// The career club's tie in the play-offs' slot, still to play: its Super Cup, none
    /// (`built`).
    pub built: Option<TieKind>,
    /// The tie is a final (`final`).
    pub is_final: bool,
    /// Its week (`week`).
    pub week: u8,
    /// Its clubs, team words: home (listed first), away (`teamA`, `teamB`).
    pub teams: [u16; 2],
    /// The Super Cup of the tie built last this season, none for an older save's (`last`).
    pub last: Option<TieKind>,
}

/// What a step reads of the career.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuperCupCareer {
    /// The cups play: a club's career, not a national team's (upstream `_gameType` 4, not
    /// `_isNationalSelector`).
    pub plays: bool,
    /// The seasons the world has ended (`g_worldCups.seasons`).
    pub seasons: u8,
    /// The career club's team word (`_careerTeam`'s file and ordinal).
    pub club: u16,
    /// Its country (`World_FileCountry` of its file).
    pub country: u8,
    /// The play-offs' slot can take a tie but for the Super Cups' own still to play: no world
    /// play-off holds it, and it is empty, the Super Cups' own, or another world cup's tie
    /// decided and giving way (`slot4_free`).
    pub slot_free: bool,
}

/// A world's Super Cups, on its data.
#[derive(Debug, Clone, Copy)]
pub struct SuperCups<'a> {
    /// The world's Super Cups.
    pub data: &'a SuperCupsData,
}

/// The season a season end of `seasons` ended is kept as (`this_season`: plus 1, a byte).
fn this_season(seasons: u8) -> u8 {
    seasons.wrapping_add(1)
}

/// Whether `season` is the season end just past (`last_season`).
fn last_season(season: u8, seasons: u8) -> bool {
    season != 0 && season == seasons
}

/// A decision's seed: the Mod's season byte's step plus `seed` (`gp_seas() * 7919u + seed`).
fn decision_seed(seasons: u8, seed: u32) -> u32 {
    (MOD_FIRST_SEASON + u32::from(seasons))
        .wrapping_mul(SEED_STEP)
        .wrapping_add(seed)
}

/// A club's team word (the file high).
fn word(club: Club) -> u16 {
    u16::from_be_bytes([club.file, club.ordinal])
}

impl SuperCups<'_> {
    /// The Super Cup of `league`'s index, none (`entry_of`).
    fn entry_of(&self, league: SuperCupLeague) -> Option<usize> {
        self.data.cups.iter().position(|cup| cup.league == league)
    }

    /// The slot's record of the tie of Super Cup `cup` (`make_record`): one match at its week,
    /// extra time before penalties as the cup's, its clubs as listed.
    fn record(&self, state: &SuperCupState, cup: &SuperCupData) -> SlotCup {
        SlotCup {
            comp_id: self.data.comp_id,
            team_number: NO_COUNTRY,
            weeks: [state.week; 2],
            round_rules: vec![if cup.extra_time {
                ONE_MATCH_EXTRA_TIME
            } else {
                ONE_MATCH_PENALTIES
            }],
            names: cup.names.clone(),
            teams: state.teams.to_vec(),
            continental: state.uefa_tie(),
        }
    }
}

/// The tests' Super Cups: Italy's one match (file 20, its cup's winner or finalist), Spain's
/// final four (file 35), Mexico's of its stage titles (file 60, play-offs 3 and 5), the UEFA
/// Super Cup.
#[cfg(test)]
pub(crate) fn test_cups() -> SuperCupsData {
    use openswos_world_rules_resource::{EntrantRule, SuperCupEntrant};
    let entrant = |rule, fallback, file, ordinal| SuperCupEntrant {
        rule,
        fallback,
        first_season: Club { file, ordinal },
    };
    let cup = |league, entrants, names: [&str; 2]| SuperCupData {
        league,
        seed: 130,
        from_second_season: false,
        early: false,
        week: 93,
        final_week: 93,
        extra_time: false,
        entrants,
        titles: [0, 0],
        names: names.map(str::to_owned),
        record: names[0].to_owned(),
    };
    let italy = cup(
        SuperCupLeague::Country(20),
        vec![
            entrant(EntrantRule::Champion, None, 20, 0),
            entrant(
                EntrantRule::CupWinner,
                Some(EntrantRule::CupFinalist),
                20,
                8,
            ),
        ],
        ["ITALIAN SUPER CUP", "SUPER CUP"],
    );
    let spain = SuperCupData {
        seed: 132,
        early: true,
        week: 104,
        final_week: 105,
        extra_time: true,
        ..cup(
            SuperCupLeague::Country(35),
            vec![
                entrant(EntrantRule::Champion, None, 35, 0),
                entrant(EntrantRule::CupFinalist, Some(EntrantRule::Third), 35, 3),
                entrant(EntrantRule::CupWinner, Some(EntrantRule::Third), 35, 9),
                entrant(EntrantRule::Second, Some(EntrantRule::Third), 35, 1),
            ],
            ["SPANISH SUPER CUP", "SUPER CUP"],
        )
    };
    let mexico = SuperCupData {
        seed: 0,
        from_second_season: true,
        week: 54,
        final_week: 54,
        titles: [3, 5],
        ..cup(
            SuperCupLeague::Country(60),
            vec![
                entrant(EntrantRule::FirstTitle, None, 60, 4),
                entrant(EntrantRule::SecondTitle, None, 60, 2),
            ],
            ["CAMPEON DE CAMPEONES", "CAMP. DE CAMP."],
        )
    };
    let uefa = SuperCupData {
        seed: 0,
        from_second_season: true,
        early: true,
        week: 58,
        final_week: 58,
        ..cup(
            SuperCupLeague::Uefa,
            vec![
                entrant(EntrantRule::ChampionsLeague, None, 13, 0),
                entrant(
                    EntrantRule::EuropaLeague,
                    Some(EntrantRule::ConferenceLeague),
                    8,
                    3,
                ),
            ],
            ["UEFA SUPER CUP", "UEFA S. CUP"],
        )
    };
    SuperCupsData {
        comp_id: 249,
        cups: vec![italy, spain, mexico, uefa],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tie_s_cup_and_the_rounds_are_their_codes() {
        for kind in [TieKind::National, TieKind::Uefa] {
            assert_eq!(TieKind::try_from(u8::from(kind)), Ok(kind));
        }
        assert_eq!(u8::from(TieKind::Uefa), 2);
        assert_eq!(TieKind::try_from(0), Err(0));
        for round in [
            NationalRound::Open,
            NationalRound::SemiFinal,
            NationalRound::FinalDue,
            NationalRound::Done,
        ] {
            assert_eq!(NationalRound::try_from(u8::from(round)), Ok(round));
        }
        assert_eq!(u8::from(NationalRound::Done), 3);
        assert_eq!(NationalRound::try_from(4), Err(4));
        for round in [UefaRound::Open, UefaRound::Built, UefaRound::Done] {
            assert_eq!(UefaRound::try_from(u8::from(round)), Ok(round));
        }
        assert_eq!(u8::from(UefaRound::Done), 3);
        assert_eq!(UefaRound::try_from(2), Err(2));
    }

    #[test]
    fn a_season_end_is_kept_as_the_next_and_read_in_it() {
        assert_eq!(this_season(0), 1);
        assert_eq!(this_season(u8::MAX), 0, "a byte, as upstream's");
        assert!(last_season(1, 1));
        assert!(!last_season(0, 0), "none");
        assert!(!last_season(1, 2));
    }

    #[test]
    fn a_decision_s_seed_steps_by_season() {
        assert_eq!(decision_seed(0, 130), 126 * 7919 + 130);
        assert_eq!(decision_seed(2, 0), 128 * 7919);
    }

    #[test]
    fn a_tie_s_record_is_one_match_at_its_week() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let state = SuperCupState {
            week: 104,
            teams: [0x2300, 0x2301],
            ..SuperCupState::default()
        };
        let spain = cups.record(&state, &data.cups[1]);
        assert_eq!(
            spain,
            SlotCup {
                comp_id: 249,
                team_number: -1,
                weeks: [104, 104],
                round_rules: vec![0x14],
                names: ["SPANISH SUPER CUP".to_owned(), "SUPER CUP".to_owned()],
                teams: vec![0x2300, 0x2301],
                continental: false,
            }
        );
        let italy = cups.record(&state, &data.cups[0]);
        assert_eq!(italy.round_rules, vec![0x04], "penalties after 90 minutes");
        let uefa = SuperCupState {
            built: Some(TieKind::Uefa),
            ..state.clone()
        };
        assert!(
            cups.record(&uefa, &data.cups[3]).continental,
            "the UEFA Super Cup's tie: the continental track"
        );
        assert_eq!(cups.entry_of(SuperCupLeague::Uefa), Some(3));
        assert_eq!(cups.entry_of(SuperCupLeague::Country(8)), None);
    }
}
