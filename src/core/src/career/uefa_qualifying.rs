//! A world's UEFA qualifying rounds in the career (docs/PLAN.md M8 #6g2; upstream
//! src/uefa_coef.c `UefaQual_*`, the SWOS 96/97 Mod's tools/uefaq.py `uq_country`, `uq_fill`
//! and `uq_post`, MIT, Davide Lorigliola): at a season's end, each European country's top 9 and
//! cup winner seen (`country`: the first one closing the season's coefficients, the qualifying
//! ties' points with them), then the qualifying rounds played over them (`fill`: the holders,
//! the European Performance Spots, the seed, the career club; the lists' entrants, in order),
//! then the records of the clubs the career club may meet in its ties that no list has, for the
//! transfer market's pool (`post`). Then the career club's ties, one by one ([`ties`]: upstream
//! `make_tie`, `UefaQual_SeasonTie`, `UefaQual_RestoreTie`, `UefaQual_TieDecided`,
//! `UefaQual_Daily`, `UefaQual_RoundStringIndex`).
//!
//! What the season end sees lives as long as the process does in upstream's statics (the clubs'
//! records, the input, the ranking): [`UefaQualifying`] holds it beside the career's saved
//! bracket ([`QualifyingState`]).
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (the SWOS 96/97 Mod's uefaq.py,
//! as upstream's uefa_coef.c ports it).

mod fill;
mod ties;

use openswos_common::TeamFileNumber;
use thiserror::Error;

use super::european_entries::NONE;
use crate::competition::uefa_access::{
    CUPS, Club, LEAGUE_PLACES, QualifyingError, QualifyingState, RANK_SLOTS, RECORDED, Round,
    SeenClub,
};
use crate::competition::uefa_coef::{CloseError, CoefWorld, Coefficients, Holders};
use crate::sim::{MatchTeam, RECORD_LEN};

pub use fill::Filled;
pub use ties::TieStep;

/// The clubs of the input (`nclub`): those seen, then a slot for each title holder not seen.
const CLUBS: usize = RECORDED + CUPS;

/// An association's slots among the clubs seen: its top 9, then its cup winner's.
const ASSOCIATION_SLOTS: usize = LEAGUE_PLACES + 1;

/// The country's records the season end gives: its top 9, then its cup winner's (the run from
/// `_primaryQualifiedTeamGrids`).
const COUNTRY_RECORDS: usize = LEAGUE_PLACES + 1;

/// The cup winner's record among a country's and its slot among its association's: past the
/// league's 9.
const CUP_WINNER: usize = LEAGUE_PLACES;

/// The last association rank with places (`rk > 55`: none).
const LAST_RANK: usize = RANK_SLOTS - 1;

/// The players a club's strength prices (its first 16).
const PRICED_PLAYERS: usize = 16;

/// The Mod's team word of our team number (`modId`: `file | ordinal << 8`), and back
/// (`ourId`).
const fn swapped(team: u16) -> u16 {
    team.swap_bytes()
}

/// The team number of `record` (its first two bytes, big-endian).
fn number(record: &[u8; RECORD_LEN]) -> u16 {
    u16::from_be_bytes([record[0], record[1]])
}

/// Whether a team number names a team (not 0, not [`NONE`]).
const fn names_a_team(team: u16) -> bool {
    team != 0 && team != NONE
}

/// The world the qualifying reads: its coefficients' world (the seeds, the league phases, the
/// numbering), its leagues' play-off specs (the Mod's gplay bytes, each league's file and spec,
/// in the world's order, those with one: upstream `World_LeaguePlayoffs`).
#[derive(Debug, Clone, Copy)]
pub struct QualifyingWorld<'a> {
    /// Its coefficients' world.
    pub coefficients: CoefWorld<'a>,
    /// Its leagues' play-off specs.
    pub play_offs: &'a [(TeamFileNumber, &'a [u8])],
}

/// A tie of the career club's (upstream `make_tie`'s club, round and opponent, its contest's
/// record kept in `s_tie`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SeasonTie {
    /// The career club's team number when the tie was made (ours, `_selTeamNumber`).
    pub club: u16,
    /// Its round.
    pub round: Round,
    /// The opponent's team number (ours: `{file, ordinal}`).
    pub opponent: u16,
}

/// Why the qualifying cannot go on as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum UefaQualifyingError {
    /// The season's coefficients' close, or their ring read.
    #[error(transparent)]
    Close(#[from] CloseError),
    /// The qualifying season.
    #[error(transparent)]
    Season(#[from] QualifyingError),
    /// Fewer records than a country's (upstream reads past them).
    #[error("{0} qualified teams' records: a country's 10 at least")]
    Records(usize),
}

/// An association's row of the season's input (`UQ_IN`'s rows), its play-offs' spec owned.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Row {
    /// Whether the world has it (`present`).
    present: bool,
    /// Its top 9 (`league`).
    league: [Option<Club>; LEAGUE_PLACES],
    /// Its cup winner (`cup`).
    cup: Option<Club>,
    /// Its play-offs' spec (`eplay`).
    europe_playoffs: Option<Vec<u8>>,
}

/// A world's qualifying rounds in the career: the saved bracket and what the season end sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UefaQualifying {
    /// The season's bracket and lists (`g_uqState`): the career's, saved with it.
    pub state: QualifyingState,
    /// The clubs seen's records (`s_rec`), by their slot.
    records: Vec<[u8; RECORD_LEN]>,
    /// The associations' rows by rank (`UQ_IN`'s).
    rows: Vec<Row>,
    /// The clubs seen, then the holders not seen (`UQ_IN.club`).
    clubs: Vec<SeenClub>,
    /// Whether a season end is seeing its countries (`s_on`).
    on: bool,
    /// The associations ranked by the season end's close (`s_rankC`, `s_rankN`): none yet,
    /// empty.
    ranking: Vec<TeamFileNumber>,
    /// The season's lists and the career club's possible opponents (`UQ_OUT`, `UQ_R.pot`), once
    /// played.
    lists: [Vec<Club>; CUPS],
    /// See [`Self::lists`].
    opponents: Vec<u16>,
    /// Whether the possible opponents' records are still due to the pool (`s_pend`).
    pending: bool,
    /// The tie kept (`s_tie`: the one its record is made of), none.
    tie: Option<SeasonTie>,
    /// The career club's tie decided today: its winner, 0 none (`s_tieWinner`).
    tie_winner: u16,
}

impl Default for UefaQualifying {
    fn default() -> Self {
        Self::new()
    }
}

impl UefaQualifying {
    /// Nothing seen yet: a process's start (upstream's zeroed statics), no bracket.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: QualifyingState::default(),
            records: vec![[0; RECORD_LEN]; RECORDED],
            rows: vec![Row::default(); RANK_SLOTS],
            clubs: vec![SeenClub::default(); CLUBS],
            on: false,
            ranking: Vec::new(),
            lists: Default::default(),
            opponents: Vec::new(),
            pending: false,
            tie: None,
            tie_winner: 0,
        }
    }

    /// The associations ranked by the last season end (`s_rankC`), none yet.
    #[must_use]
    pub fn ranking(&self) -> &[TeamFileNumber] {
        &self.ranking
    }

    /// A European country's season end seen (`UefaQual_Country`), while the world keeps
    /// coefficients: the first one of a season end closes the season's coefficients
    /// (`coefficients`, the cups' title holders `holders`: the qualifying ties' points of the
    /// bracket with them, the ranking taken; a season closed already ranked again only when
    /// none was taken) and starts a fresh input. The country, its association the one of the
    /// first team of its top 9 (`records`: its top 9, then its cup winner's), is one of the
    /// ranking's first 55: each of its top 9 seen into its association's slots in order, then
    /// its cup winner (one of them, or its own slot), then its first play-offs' spec.
    ///
    /// # Errors
    ///
    /// [`UefaQualifyingError`]'s: fewer records than a country's, the coefficients' ring past
    /// its seasons.
    pub fn country(
        &mut self,
        world: &QualifyingWorld<'_>,
        coefficients: &mut Coefficients,
        (records, holders): (&[[u8; RECORD_LEN]], Holders),
    ) -> Result<(), UefaQualifyingError> {
        let coefficient_world = &world.coefficients;
        if !coefficient_world.on() {
            return Ok(());
        }
        if !self.on {
            self.on = true;
            let state = &mut self.state;
            if let Some(ranking) = coefficients
                .close_season(coefficient_world, holders, || state.coefficient_points())?
            {
                self.ranking = ranking;
            }
            if self.ranking.is_empty() {
                self.ranking = coefficients.ranking(coefficient_world);
            }
            self.rows = vec![Row::default(); RANK_SLOTS];
            self.clubs = vec![SeenClub::default(); CLUBS];
        }
        let grids: &[[u8; RECORD_LEN]; COUNTRY_RECORDS] = records
            .first_chunk()
            .ok_or(UefaQualifyingError::Records(records.len()))?;
        let Some(first) = grids[..LEAGUE_PLACES]
            .iter()
            .map(number)
            .find(|&team| names_a_team(team))
            .map(|team| association(coefficient_world, team))
        else {
            return Ok(());
        };
        let Some(rank) = self
            .ranking
            .iter()
            .position(|&country| country == first)
            .map(|at| at + 1)
            .filter(|&rank| rank <= LAST_RANK)
        else {
            return Ok(());
        };
        let base = (rank - 1) * ASSOCIATION_SLOTS;
        self.rows[rank].present = true;
        let mut seen = 0;
        for record in &grids[..LEAGUE_PLACES] {
            let team = number(record);
            if !names_a_team(team) {
                continue;
            }
            let club = self.see(coefficient_world, coefficients, (record, base + seen, rank));
            self.rows[rank].league[seen] = Some(club);
            seen += 1;
        }
        let cup_record = &grids[CUP_WINNER];
        let cup_winner = number(cup_record);
        if names_a_team(cup_winner) {
            let id = swapped(cup_winner);
            let club = match (0..seen).find(|&place| self.clubs[base + place].id == id) {
                Some(place) => club_at(base + place),
                None => self.see(
                    coefficient_world,
                    coefficients,
                    (cup_record, base + CUP_WINNER, rank),
                ),
            };
            self.rows[rank].cup = Some(club);
        }
        if self.rows[rank].europe_playoffs.is_none()
            && let Some(&(_, spec)) = world
                .play_offs
                .iter()
                .find(|(country, _)| *country == first)
        {
            self.rows[rank].europe_playoffs = Some(spec.to_vec());
        }
        Ok(())
    }

    /// The club of `record` seen at slot `slot`, of association rank `rank` (upstream `seen`):
    /// its record kept, its team word, rank, strength (its first 16 players' prices) and club
    /// coefficient.
    fn see(
        &mut self,
        world: &CoefWorld<'_>,
        coefficients: &Coefficients,
        (record, slot, rank): (&[u8; RECORD_LEN], usize, usize),
    ) -> Club {
        let team = number(record);
        let players = MatchTeam::selected(record);
        let strength = (0..PRICED_PLAYERS)
            .map(|player| u32::from(players.price(player).cast_unsigned()))
            .sum();
        self.records[slot] = *record;
        self.clubs[slot] = SeenClub {
            id: swapped(team),
            rank: u8::try_from(rank).expect("a rank within the 55"),
            coefficient: coefficients.club_coefficient(world, team),
            strength,
        };
        club_at(slot)
    }

    /// The records of the clubs the career club may meet in its ties that no list has, each
    /// the first seen of its team word, once after the season end's qualifying rounds when the
    /// career club has a tie (`UefaQual_Post`): for the transfer market's pool.
    pub fn post(&mut self) -> Vec<[u8; RECORD_LEN]> {
        if !self.pending {
            return Vec::new();
        }
        self.pending = false;
        let listed = |id: u16| {
            self.lists.iter().flatten().any(|club| {
                self.clubs
                    .get(club.index())
                    .is_some_and(|seen| seen.id == id)
            })
        };
        self.opponents
            .iter()
            .filter(|&&id| !listed(id))
            .filter_map(|&id| {
                self.clubs[..RECORDED]
                    .iter()
                    .position(|seen| seen.id == id)
                    .map(|slot| self.records[slot])
            })
            .collect()
    }
}

/// The association of the club of team number `team`: its file's country (upstream `assoc`).
fn association(world: &CoefWorld<'_>, team: u16) -> TeamFileNumber {
    let [file, _] = team.to_be_bytes();
    world.numbering.file_country(TeamFileNumber(file))
}

/// The club of slot `slot`.
fn club_at(slot: usize) -> Club {
    Club(u16::try_from(slot).expect("a slot within the 553"))
}

#[cfg(test)]
mod tests {
    use openswos_common::TeamId;
    use openswos_common::TeamOrdinal;

    use super::*;
    use crate::competition::uefa_access::{MARK, Tie};
    use crate::competition::uefa_coef::{SEASONS, SeedAssociation, SeedClub, UefaSeeds};
    use crate::sim::PLAYER_LEN;
    use crate::world::TeamNumbering;

    /// Italy's team file (ranked first: its seasons the best).
    const ITALY: u8 = 20;

    /// Spain's team file (ranked second).
    const SPAIN: u8 = 30;

    /// A file of no UEFA association.
    const BRAZIL: u8 = 42;

    /// A player record's price byte.
    const PRICE: usize = 32;

    /// The first player record's offset in a team's.
    const FIRST_PLAYER: usize = RECORD_LEN - PLAYER_LEN * PRICED_PLAYERS;

    /// The team number of `file`'s `ordinal`.
    fn team(file: u8, ordinal: u8) -> u16 {
        u16::from_be_bytes([file, ordinal])
    }

    /// A record of team `number`, each of its 16 players priced `price`.
    fn record(number: u16, price: u8) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[..2].copy_from_slice(&number.to_be_bytes());
        for player in 0..PRICED_PLAYERS {
            record[FIRST_PLAYER + player * PLAYER_LEN + PRICE] = price;
        }
        record
    }

    /// A country's records: its top 9 of `file` (ordinals 0 to 8, priced by place), its cup
    /// winner `cup`.
    fn country(file: u8, cup: u16) -> Vec<[u8; RECORD_LEN]> {
        let mut records: Vec<[u8; RECORD_LEN]> = (0..9u8)
            .map(|ordinal| record(team(file, ordinal), 10 + ordinal))
            .collect();
        records.push(record(cup, 3));
        records
    }

    /// Italy's and Spain's seeds, Italy the better; Italy's first club 40 units a season.
    fn seeds() -> UefaSeeds {
        UefaSeeds {
            associations: vec![
                SeedAssociation {
                    country: TeamFileNumber(SPAIN),
                    seasons: [8000; SEASONS],
                },
                SeedAssociation {
                    country: TeamFileNumber(ITALY),
                    seasons: [10_000; SEASONS],
                },
            ],
            clubs: vec![SeedClub {
                team: TeamId {
                    file: TeamFileNumber(ITALY),
                    ordinal: TeamOrdinal(0),
                },
                units: 40,
            }],
            cup_only: TeamFileNumber(0),
        }
    }

    /// `f` with the tests' world, its play-off specs `play_offs`.
    fn with_world<T>(
        play_offs: &[(TeamFileNumber, &[u8])],
        f: impl FnOnce(&QualifyingWorld<'_>) -> T,
    ) -> T {
        let (seeds, numbering) = (seeds(), TeamNumbering::of_second_files(Vec::new()));
        f(&QualifyingWorld {
            coefficients: CoefWorld {
                seeds: Some(&seeds),
                phases: true,
                numbering: &numbering,
            },
            play_offs,
        })
    }

    /// No holders.
    const NO_HOLDERS: Holders = [NONE; CUPS];

    #[test]
    fn the_first_country_closes_the_season_with_the_ties_points() {
        with_world(&[], |world| {
            let mut qualifying = UefaQualifying::new();
            qualifying.state.bracket = vec![Tie {
                round: Round::ClQ1,
                first_through: true,
                first: team(ITALY, 4).swap_bytes(),
                second: team(SPAIN, 4).swap_bytes(),
            }];
            let mut coefficients = Coefficients::new();
            qualifying
                .country(
                    world,
                    &mut coefficients,
                    (&country(ITALY, NONE), NO_HOLDERS),
                )
                .expect("seen");
            assert_eq!((coefficients.done, coefficients.ring), (1, 1), "closed");
            assert!(qualifying.state.bracket.is_empty(), "its points counted");
            assert_eq!(
                qualifying.ranking(),
                [TeamFileNumber(ITALY), TeamFileNumber(SPAIN)]
            );
            let winner = coefficients
                .clubs
                .iter()
                .find(|club| club.team == team(ITALY, 4));
            assert_eq!(winner.map(|club| club.seasons[0]), Some(12));
            coefficients.ring = 0;
            qualifying
                .country(
                    world,
                    &mut coefficients,
                    (&country(SPAIN, NONE), NO_HOLDERS),
                )
                .expect("seen");
            assert_eq!(coefficients.ring, 0, "once a season end");
        });
    }

    #[test]
    fn a_closed_season_is_ranked_again_only_when_none_was_taken() {
        with_world(&[], |world| {
            let mut coefficients = Coefficients::new();
            coefficients.init = 1;
            coefficients.done = 1;
            coefficients.seasons[0][usize::from(SPAIN)] = 1;
            let mut qualifying = UefaQualifying::new();
            qualifying
                .country(
                    world,
                    &mut coefficients,
                    (&country(ITALY, NONE), NO_HOLDERS),
                )
                .expect("seen");
            assert_eq!(
                qualifying.ranking(),
                [TeamFileNumber(SPAIN), TeamFileNumber(ITALY)]
            );
            qualifying.on = false;
            coefficients.seasons[0][usize::from(ITALY)] = 2;
            qualifying
                .country(
                    world,
                    &mut coefficients,
                    (&country(ITALY, NONE), NO_HOLDERS),
                )
                .expect("seen");
            assert_eq!(
                qualifying.ranking(),
                [TeamFileNumber(SPAIN), TeamFileNumber(ITALY)],
                "the one taken kept"
            );
        });
    }

    #[test]
    fn a_country_s_top_9_and_cup_winner_are_seen_by_its_rank() {
        let spec: &[u8] = &[1, 2, 3];
        let other: &[u8] = &[4];
        let play_offs = [
            (TeamFileNumber(ITALY), other),
            (TeamFileNumber(SPAIN), spec),
            (TeamFileNumber(SPAIN), other),
        ];
        with_world(&play_offs, |world| {
            let mut qualifying = UefaQualifying::new();
            let mut coefficients = Coefficients::new();
            let mut records = country(SPAIN, team(SPAIN, 12));
            records[0] = record(0, 0);
            records[3] = record(NONE, 0);
            qualifying
                .country(world, &mut coefficients, (&records, NO_HOLDERS))
                .expect("seen");
            let row = &qualifying.rows[2];
            assert!(row.present);
            let seen: Vec<usize> = row
                .league
                .iter()
                .flatten()
                .map(|club| club.index())
                .collect();
            assert_eq!(
                seen,
                [10, 11, 12, 13, 14, 15, 16],
                "rank 2's slots, in order"
            );
            assert_eq!(row.league[7], None);
            assert_eq!(row.cup, Some(Club(19)), "its own slot");
            assert_eq!(
                row.europe_playoffs.as_deref(),
                Some(spec),
                "its country's first"
            );
            assert_eq!(
                qualifying.clubs[10],
                SeenClub {
                    id: team(SPAIN, 1).swap_bytes(),
                    rank: 2,
                    coefficient: 8000 * 4 / 625,
                    strength: 11 * 16,
                }
            );
            assert_eq!(qualifying.records[11], records[2]);
            assert_eq!(qualifying.records[19], records[9]);
            let mut italy = country(ITALY, team(ITALY, 6));
            italy[9][2] = 1;
            qualifying
                .country(world, &mut coefficients, (&italy, NO_HOLDERS))
                .expect("seen");
            assert_eq!(qualifying.rows[1].cup, Some(Club(6)), "one of its top 9");
            assert_eq!(
                qualifying.clubs[0].coefficient, 160,
                "its seeded units, 4 seasons"
            );
            assert_eq!(qualifying.records[9], [0; RECORD_LEN], "no own slot");
            assert_eq!(qualifying.rows[1].europe_playoffs.as_deref(), Some(other));
        });
    }

    #[test]
    fn a_country_of_no_ranked_association_or_no_team_is_not_seen() {
        with_world(&[], |world| {
            let mut qualifying = UefaQualifying::new();
            let mut coefficients = Coefficients::new();
            qualifying
                .country(
                    world,
                    &mut coefficients,
                    (&country(BRAZIL, NONE), NO_HOLDERS),
                )
                .expect("not seen");
            let empty = vec![record(0, 0); COUNTRY_RECORDS];
            qualifying
                .country(world, &mut coefficients, (&empty, NO_HOLDERS))
                .expect("not seen");
            assert!(qualifying.on, "the season end begun");
            assert!(qualifying.rows.iter().all(|row| !row.present));
            assert_eq!(
                qualifying.country(world, &mut coefficients, (&empty[..9], NO_HOLDERS)),
                Err(UefaQualifyingError::Records(9))
            );
        });
    }

    #[test]
    fn a_world_without_coefficients_sees_nothing() {
        let (seeds, numbering) = (seeds(), TeamNumbering::of_second_files(Vec::new()));
        let world = QualifyingWorld {
            coefficients: CoefWorld {
                seeds: Some(&seeds),
                phases: false,
                numbering: &numbering,
            },
            play_offs: &[],
        };
        let mut qualifying = UefaQualifying::new();
        let mut coefficients = Coefficients::new();
        qualifying
            .country(
                &world,
                &mut coefficients,
                (&country(ITALY, NONE), NO_HOLDERS),
            )
            .expect("nothing");
        assert_eq!(qualifying, UefaQualifying::new());
        assert_eq!(coefficients, Coefficients::new());
        assert_eq!(
            qualifying.fill(&world, &coefficients, NO_HOLDERS, None),
            Ok(Filled::default())
        );
        assert!(qualifying.post().is_empty());
    }

    /// A season end of Italy's and Spain's: the career club `club`, the holders `holders`.
    fn season_end(
        world: &QualifyingWorld<'_>,
        holders: Holders,
        club: Option<u16>,
    ) -> (UefaQualifying, Filled) {
        let mut qualifying = UefaQualifying::new();
        let mut coefficients = Coefficients::new();
        for (file, cup) in [(ITALY, team(ITALY, 11)), (SPAIN, team(SPAIN, 2))] {
            qualifying
                .country(world, &mut coefficients, (&country(file, cup), holders))
                .expect("seen");
        }
        let filled = qualifying
            .fill(world, &coefficients, holders, club)
            .expect("played");
        (qualifying, filled)
    }

    #[test]
    fn the_rounds_list_the_clubs_seen_the_holders_after() {
        with_world(&[], |world| {
            let holders = [team(ITALY, 0), team(BRAZIL, 1), NONE];
            let (qualifying, filled) = season_end(world, holders, None);
            assert!(!qualifying.on);
            assert_eq!(qualifying.state.mark, MARK);
            let unseen = qualifying.clubs[RECORDED + 1];
            assert_eq!((unseen.id, unseen.rank), (team(BRAZIL, 1).swap_bytes(), 0));
            let listed: Vec<u16> = filled
                .entrants
                .iter()
                .map(|(_, record)| number(record))
                .collect();
            assert!(!listed.is_empty());
            assert!(!listed.contains(&team(ITALY, 0)), "the holders join after");
            for (cup, record) in &filled.entrants {
                let slot = qualifying.records.iter().position(|seen| seen == record);
                let club = slot.map(club_at).expect("a club seen");
                assert!(qualifying.lists[cup.index()].contains(&club));
            }
            assert_eq!(qualifying.tie, None, "no career club");
            assert!(!qualifying.pending);
            let mut again = qualifying.clone();
            assert!(again.post().is_empty(), "no tie: nothing due");
            assert_eq!(
                again.fill(world, &Coefficients::new(), holders, None),
                Ok(Filled::default()),
                "once a season end"
            );
        });
    }

    #[test]
    fn the_career_club_s_first_tie_brings_its_opponents_records() {
        with_world(&[], |world| {
            let (mut qualifying, club) = [ITALY, SPAIN]
                .into_iter()
                .flat_map(|file| (0..9).map(move |ordinal| team(file, ordinal)))
                .find_map(|club| {
                    let (qualifying, _) = season_end(world, NO_HOLDERS, Some(club));
                    qualifying
                        .season_tie(club)
                        .is_some()
                        .then_some((qualifying, club))
                })
                .expect("a club with a tie");
            let tie = qualifying.season_tie(club).expect("a tie");
            assert_eq!(tie.club, club);
            assert_eq!(qualifying.state.manager, club.swap_bytes());
            assert!(qualifying.pending);
            let opponents = qualifying.opponents.clone();
            assert!(opponents.contains(&tie.opponent.swap_bytes()));
            let due = qualifying.post();
            let listed = |id: u16| {
                qualifying
                    .lists
                    .iter()
                    .flatten()
                    .any(|club| qualifying.clubs[club.index()].id == id)
            };
            let expected: Vec<[u8; RECORD_LEN]> = opponents
                .iter()
                .filter(|&&id| !listed(id))
                .filter_map(|&id| {
                    let slot = qualifying.clubs[..RECORDED]
                        .iter()
                        .position(|seen| seen.id == id);
                    slot.map(|slot| qualifying.records[slot])
                })
                .collect();
            assert_eq!(due, expected);
            assert!(qualifying.post().is_empty(), "once");
            let (national, _) = season_end(world, NO_HOLDERS, None);
            assert_eq!(national.state.manager, 0, "a national coach's: none");
        });
    }

    #[test]
    fn the_performance_spots_are_the_last_season_s_best_two() {
        let mut qualifying = UefaQualifying::new();
        qualifying.ranking = [ITALY, SPAIN, BRAZIL].map(TeamFileNumber).to_vec();
        let mut coefficients = Coefficients::new();
        coefficients.seasons[SEASONS - 1][usize::from(SPAIN)] = 5;
        coefficients.seasons[SEASONS - 1][usize::from(BRAZIL)] = 5;
        assert_eq!(qualifying.performance_spots(&coefficients), Ok([2, 3]));
        coefficients.ring = 2;
        coefficients.seasons[1][usize::from(ITALY)] = u32::MAX;
        coefficients.seasons[1][usize::from(BRAZIL)] = 1;
        assert_eq!(
            qualifying.performance_spots(&coefficients),
            Ok([3, 2]),
            "compared as signed"
        );
        coefficients.ring = 9;
        assert_eq!(
            qualifying.performance_spots(&coefficients),
            Err(CloseError::RingPastSeasons(9))
        );
    }
}
