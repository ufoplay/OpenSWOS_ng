//! A world's UEFA coefficients (upstream src/uefa_coef.c's `UefaCoef_*`, include/uefa_coef.h;
//! the SWOS 96/97 Mod's tools/uefacoef.py, MIT, Davide Lorigliola; docs/PLAN.md M5 #9b8).
//!
//! Points are in eighths (units): a league-phase win 16, a draw 8; the Champions League's league
//! phase 48 to each club; the league phase's top 24 places a bonus; each knockout round reached
//! from the round of 16 12, 8 or 4 by cup; a knockout tie's winner 24, its loser 8; the final's
//! winner 16; a qualifying tie's winner 12, its loser 4 (the career's qualifying, M7, gives
//! them). A club's coefficient is its points of the last 5 seasons, at least a fifth of its
//! association's; an association's season is its clubs' points over its clubs (thousandths of
//! points), its coefficient its 5 seasons'.
//!
//! A career starts from the world's seeds (`rules/uefa_seeds.json`, upstream `WorldUefaSeeds`:
//! the UEFA associations in the pack's order, the ranking's on a tie, each its last 5 seasons;
//! the clubs', a season's units each; the association with a cup winner and no league). The
//! state is upstream's `UefaCoefState` (saved with the career: career_save's `UefaCoef`), made
//! from the seeds at its first use; the league phase's host reaches it (`stage_start`, `result`,
//! `phase_end`, `draw`, `pot_key`), the season end closes it (`close_season`).
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (the SWOS 96/97 Mod's
//! uefacoef.py, as upstream's uefa_coef.c ports it).

mod season;

use openswos_common::{TeamFileNumber, TeamId};

use crate::team_numbering::TeamNumbering;

pub use season::{CloseError, Holders, QualifyingPoints};

/// The seasons a coefficient sums (the ring's, `seasons[5]`).
pub const SEASONS: usize = 5;

/// The associations, by team file (`[256]`).
pub const ASSOCIATIONS: usize = 256;

/// The clubs the state keeps at most (`UEFA_COEF_CLUBS`).
pub const CLUBS: usize = 1024;

/// The league-phase cups: competition ids 0 to 2.
pub const CUPS: usize = 3;

/// A knockout round's clubs kept at most (`prev[3][16]`).
pub const KNOCKOUT_CLUBS: usize = 16;

/// A final's clubs.
pub const FINALISTS: usize = 2;

/// The associations ranked at most (`s_rankC[64]`).
const RANKED: usize = 64;

/// The Champions League's competition id.
const CHAMPIONS_LEAGUE: u8 = 0;

/// An association's 5 seasons, thousandths of points, to a fifth of a club's units: / 5 / 1000
/// * 8.
const FLOOR_DIVISOR: u32 = 625;

/// How far a pot key's coefficient is shifted (the squad value below it).
const KEY_SHIFT: u32 = 10;

/// A pot key's squad value at most.
const KEY_VALUE_MAX: u32 = 1023;

/// The Champions League holder's pot key: first of all.
const HOLDER_KEY: u32 = u32::MAX;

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

/// The world around the coefficients: its seeds (none, no coefficients), whether it plays
/// league phases, its numbering (a club's association: its team file's country).
#[derive(Debug, Clone, Copy)]
pub struct CoefWorld<'a> {
    /// Its seeds.
    pub seeds: Option<&'a UefaSeeds>,
    /// Whether it plays league phases (upstream `World_LeaguePhaseCups`).
    pub phases: bool,
    /// Its numbering.
    pub numbering: &'a TeamNumbering,
}

impl CoefWorld<'_> {
    /// Whether it keeps coefficients (upstream `UefaCoef_On`): seeds of an association, and
    /// league phases.
    #[must_use]
    pub fn on(&self) -> bool {
        self.phases
            && self
                .seeds
                .is_some_and(|seeds| !seeds.associations.is_empty())
    }

    /// The association of the club of team word `team` (upstream `assoc`): its file's country.
    fn association(&self, team: u16) -> usize {
        let [file, _] = team.to_be_bytes();
        usize::from(self.numbering.file_country(TeamFileNumber(file)).0)
    }

    /// Each team file's association, none in a world that keeps no coefficients ([`Self::on`]).
    #[must_use]
    pub fn associations(&self) -> Option<Associations> {
        self.on().then(|| {
            Associations(
                (0..=u8::MAX)
                    .map(|file| self.numbering.file_country(TeamFileNumber(file)).0)
                    .collect(),
            )
        })
    }

    /// The associations ranked (upstream `rank_into`): the seeds' first 64 by their 5 seasons
    /// in `seasons`, best first, the pack's order on a tie.
    fn ranking(&self, seasons: &[[u32; ASSOCIATIONS]; SEASONS]) -> Vec<TeamFileNumber> {
        let mut ranked: Vec<(TeamFileNumber, u32)> = self
            .seeds
            .map(|seeds| seeds.associations.as_slice())
            .unwrap_or_default()
            .iter()
            .take(RANKED)
            .map(|association| {
                let country = association.country;
                let total = seasons.iter().fold(0u32, |total, season| {
                    total.wrapping_add(season[usize::from(country.0)])
                });
                (country, total)
            })
            .collect();
        // Faithful to the original: an insertion sort, the earlier first on a tie.
        ranked.sort_by(|(_, first), (_, second)| second.cmp(first));
        ranked.into_iter().map(|(country, _)| country).collect()
    }
}

/// Each team file's association (its country), by file number, in a world that keeps
/// coefficients (upstream `assoc`, while `UefaCoef_On`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Associations(Vec<u8>);

/// A club's coefficient (`UefaClubCoef`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ClubCoef {
    /// Its team word.
    pub team: u16,
    /// This season's units.
    pub points: u16,
    /// The ring's seasons' units.
    pub seasons: [u16; SEASONS],
}

/// A world's coefficients (upstream `UefaCoefState`, `g_uefaCoef`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Coefficients {
    /// Whether made from the seeds (at its first use), 0 not yet.
    pub init: u8,
    /// The ring's season this one enters.
    pub ring: u8,
    /// Whether the season is closed, 0 not yet.
    pub done: u8,
    /// Each association's clubs this season (its divisor).
    pub teams: [u8; ASSOCIATIONS],
    /// Each association's units this season.
    pub points: [u32; ASSOCIATIONS],
    /// Each ring season's associations' coefficients, thousandths of points.
    pub seasons: [[u32; ASSOCIATIONS]; SEASONS],
    /// The clubs', at most 1024.
    pub clubs: Vec<ClubCoef>,
    /// Each cup's previous knockout round's clubs.
    pub previous_counts: [u8; CUPS],
    /// See `previous_counts`.
    pub previous: [[u16; KNOCKOUT_CLUBS]; CUPS],
    /// Each cup's final's clubs.
    pub finals: [[u16; FINALISTS]; CUPS],
    /// Whether each cup's league phase ended, 0 not yet.
    pub phase_ended: [u8; CUPS],
}

impl Default for Coefficients {
    fn default() -> Self {
        Self {
            init: 0,
            ring: 0,
            done: 0,
            teams: [0; ASSOCIATIONS],
            points: [0; ASSOCIATIONS],
            seasons: [[0; ASSOCIATIONS]; SEASONS],
            clubs: Vec::new(),
            previous_counts: [0; CUPS],
            previous: [[0; KNOCKOUT_CLUBS]; CUPS],
            finals: [[0; FINALISTS]; CUPS],
            phase_ended: [0; CUPS],
        }
    }
}

impl Coefficients {
    /// None kept yet: a game's start (upstream's zeroed `g_uefaCoef`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A new career, or a save without them (upstream `UefaCoef_Reset`'s part): made from the
    /// seeds again at the next use. Faithful to the original: the rest is kept until then.
    pub fn reset(&mut self) {
        self.init = 0;
    }

    /// The club of team word `team`, made when `make` and there is room (upstream `club`).
    fn club(&mut self, team: u16, make: bool) -> Option<&mut ClubCoef> {
        if let Some(at) = self.clubs.iter().position(|club| club.team == team) {
            return self.clubs.get_mut(at);
        }
        if !make || self.clubs.len() >= CLUBS {
            return None;
        }
        self.clubs.push(ClubCoef {
            team,
            ..ClubCoef::default()
        });
        self.clubs.last_mut()
    }

    /// Made from the seeds (upstream `init`): all cleared, each association's 5 seasons, each
    /// club's season's units for all 5.
    fn init(&mut self, world: &CoefWorld<'_>) {
        *self = Self {
            init: 1,
            ..Self::default()
        };
        let Some(seeds) = world.seeds else {
            return;
        };
        for association in &seeds.associations {
            for (season, &units) in self.seasons.iter_mut().zip(&association.seasons) {
                season[usize::from(association.country.0)] = units;
            }
        }
        for seed in &seeds.clubs {
            let team = u16::from_be_bytes([seed.team.file.0, seed.team.ordinal.0]);
            if let Some(club) = self.club(team, true) {
                club.seasons = [seed.units; SEASONS];
            }
        }
    }

    /// Whether competition `competition` is a cup of a world that keeps coefficients, the state
    /// made at its first use (upstream `ok`).
    fn ok(&mut self, world: &CoefWorld<'_>, competition: u8) -> bool {
        if usize::from(competition) >= CUPS || !world.on() {
            return false;
        }
        if self.init == 0 {
            self.init(world);
        }
        true
    }

    /// `units` to the club of team word `team` this season, and to its association (upstream
    /// `add`).
    fn add(&mut self, world: &CoefWorld<'_>, team: u16, units: u32) {
        let association = world.association(team);
        self.points[association] = self.points[association].wrapping_add(units);
        if let Some(club) = self.club(team, true) {
            // Faithful to the original: a club's season's units wrap as a word.
            let [low, high, ..] = (u32::from(club.points).wrapping_add(units)).to_le_bytes();
            club.points = u16::from_le_bytes([low, high]);
        }
    }

    /// The coefficient of the club of team word `team` (upstream `UefaCoef_Club`): its units of
    /// the 5 seasons, at least a fifth of its association's. Faithful to the original: read as
    /// the state stands, not made from the seeds.
    #[must_use]
    pub fn club_coefficient(&self, world: &CoefWorld<'_>, team: u16) -> u32 {
        self.coefficient_in(world.association(team), team)
    }

    /// [`Self::club_coefficient`] of a world of these `associations`.
    #[must_use]
    pub(crate) fn coefficient_by(&self, associations: &Associations, team: u16) -> u32 {
        let [file, _] = team.to_be_bytes();
        let association = associations.0.get(usize::from(file)).copied();
        self.coefficient_in(association.map_or(0, usize::from), team)
    }

    /// The coefficient of the club of team word `team` of association `association`.
    fn coefficient_in(&self, association: usize, team: u16) -> u32 {
        let own = self
            .clubs
            .iter()
            .find(|club| club.team == team)
            .map_or(0, |club| {
                club.seasons.iter().map(|&units| u32::from(units)).sum()
            });
        let floor = self.seasons.iter().fold(0u32, |total, season| {
            total.wrapping_add(season[association])
        }) / FLOOR_DIVISOR;
        floor.max(own)
    }

    /// The pot key of the club of team word `team` in competition `competition`, `value` its
    /// squad's value (upstream `UefaCoef_PotKey`): the coefficient, the value breaking ties; the
    /// Champions League holder `holder` first; `value` itself in a world without coefficients.
    pub fn pot_key(
        &mut self,
        world: &CoefWorld<'_>,
        (competition, team): (u8, u16),
        value: u32,
        holder: u16,
    ) -> u32 {
        if !self.ok(world, competition) {
            return value;
        }
        if competition == CHAMPIONS_LEAGUE && team == holder {
            return HOLDER_KEY;
        }
        (self.club_coefficient(world, team) << KEY_SHIFT).wrapping_add(value.min(KEY_VALUE_MAX))
    }

    /// The associations ranked now, best first (upstream `rank`: the seeds' first 64 by their
    /// 5 seasons, the pack's order on a tie), as the state stands.
    #[must_use]
    pub fn ranking(&self, world: &CoefWorld<'_>) -> Vec<TeamFileNumber> {
        world.ranking(&self.seasons)
    }

    /// The rank of association `country` now, from 1, 0 none (upstream
    /// `UefaCoef_AssociationRank`, a league table's European places), the state made from the
    /// seeds first when no European match has made it (else every association ties at zero,
    /// ranked in the pack's order).
    pub fn association_rank(&mut self, world: &CoefWorld<'_>, country: TeamFileNumber) -> i32 {
        if !self.ok(world, CHAMPIONS_LEAGUE) {
            return 0;
        }
        self.ranking(world)
            .iter()
            .position(|&ranked| ranked == country)
            .map_or(0, |at| i32::try_from(at).expect("64 associations") + 1)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use openswos_common::TeamOrdinal;
    use openswos_world_rules_resource::SecondFile;

    use super::*;

    /// England's team file.
    pub(crate) const ENGLAND: u8 = 8;

    /// England's second team file.
    pub(crate) const SECOND: u8 = 198;

    /// Italy's team file.
    pub(crate) const ITALY: u8 = 20;

    /// A numbering with England's second file.
    pub(crate) fn numbering() -> TeamNumbering {
        TeamNumbering::of_second_files(vec![SecondFile {
            country: TeamFileNumber(ENGLAND),
            file: TeamFileNumber(SECOND),
        }])
    }

    /// The team word of `file`'s `ordinal`.
    pub(crate) fn word(file: u8, ordinal: u8) -> u16 {
        u16::from_be_bytes([file, ordinal])
    }

    /// England's seasons 8000 a season, Italy's 10000; England's club 1 seeded 20 units.
    pub(crate) fn seeds() -> UefaSeeds {
        let club = |file, ordinal, units| SeedClub {
            team: TeamId {
                file: TeamFileNumber(file),
                ordinal: TeamOrdinal(ordinal),
            },
            units,
        };
        UefaSeeds {
            associations: vec![
                SeedAssociation {
                    country: TeamFileNumber(ENGLAND),
                    seasons: [8000; SEASONS],
                },
                SeedAssociation {
                    country: TeamFileNumber(ITALY),
                    seasons: [10_000; SEASONS],
                },
            ],
            clubs: vec![club(ENGLAND, 1, 20)],
            cup_only: TeamFileNumber(ENGLAND),
        }
    }

    pub(crate) fn world<'a>(seeds: &'a UefaSeeds, numbering: &'a TeamNumbering) -> CoefWorld<'a> {
        CoefWorld {
            seeds: Some(seeds),
            phases: true,
            numbering,
        }
    }

    #[test]
    fn a_world_keeps_coefficients_with_seeds_and_league_phases() {
        let (seeds, numbering) = (seeds(), numbering());
        let on = world(&seeds, &numbering);
        assert!(on.on());
        assert!(
            !CoefWorld {
                phases: false,
                ..on
            }
            .on()
        );
        assert!(!CoefWorld { seeds: None, ..on }.on());
        let empty = UefaSeeds {
            associations: Vec::new(),
            ..seeds.clone()
        };
        assert!(!world(&empty, &numbering).on());
    }

    #[test]
    fn a_club_s_association_is_its_file_s_country() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        assert_eq!(world.association(word(SECOND, 3)), usize::from(ENGLAND));
        assert_eq!(world.association(word(ITALY, 3)), usize::from(ITALY));
    }

    #[test]
    fn the_associations_rank_by_their_5_seasons_the_pack_s_order_on_a_tie() {
        let (mut seeds, numbering) = (seeds(), numbering());
        let mut seasons = [[0; ASSOCIATIONS]; SEASONS];
        seasons[0][usize::from(ENGLAND)] = 7;
        seasons[4][usize::from(ITALY)] = 5;
        seasons[1][usize::from(ITALY)] = 2;
        let ranked = |seeds: &UefaSeeds, seasons: &[[u32; ASSOCIATIONS]; SEASONS]| {
            world(seeds, &numbering).ranking(seasons)
        };
        assert_eq!(
            ranked(&seeds, &seasons),
            [TeamFileNumber(ENGLAND), TeamFileNumber(ITALY)]
        );
        seasons[2][usize::from(ITALY)] = 1;
        assert_eq!(
            ranked(&seeds, &seasons),
            [TeamFileNumber(ITALY), TeamFileNumber(ENGLAND)]
        );
        seasons[3][usize::from(ENGLAND)] = 1;
        assert_eq!(
            ranked(&seeds, &seasons),
            [TeamFileNumber(ENGLAND), TeamFileNumber(ITALY)],
            "a tie: the pack's order"
        );
        let many = seeds.associations[0];
        seeds.associations = vec![many; RANKED + 1];
        assert_eq!(ranked(&seeds, &seasons).len(), RANKED);
    }

    #[test]
    fn the_state_is_made_from_the_seeds_at_its_first_use() {
        let (mut seeds, numbering) = (seeds(), numbering());
        seeds.clubs.push(SeedClub {
            units: 30,
            ..seeds.clubs[0]
        });
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        state.ring = 3;
        state.points[usize::from(ITALY)] = 9;
        assert!(!state.ok(&world, 3), "not a cup");
        assert_eq!(state.init, 0);
        assert!(state.ok(&world, 2));
        assert_eq!((state.init, state.ring), (1, 0), "all cleared");
        assert_eq!(state.points[usize::from(ITALY)], 0);
        assert_eq!(state.seasons[4][usize::from(ITALY)], 10_000);
        assert_eq!(
            state.clubs,
            [ClubCoef {
                team: word(ENGLAND, 1),
                points: 0,
                seasons: [30; SEASONS],
            }],
            "a club seeded twice: once, the last's"
        );
        state.points[usize::from(ITALY)] = 9;
        assert!(state.ok(&world, 0));
        assert_eq!(state.points[usize::from(ITALY)], 9, "made once");
        state.reset();
        assert_eq!(
            (state.init, state.points[usize::from(ITALY)]),
            (0, 9),
            "kept until the next use"
        );
        let off = CoefWorld {
            phases: false,
            ..world
        };
        assert!(!state.ok(&off, 0));
        assert_eq!(state.init, 0);
    }

    #[test]
    fn a_club_is_kept_while_there_is_room() {
        let mut state = Coefficients::new();
        assert!(state.club(word(ENGLAND, 0), false).is_none());
        for ordinal in 0..CLUBS {
            let [low, high, ..] = ordinal.to_le_bytes();
            assert!(state.club(u16::from_le_bytes([low, high]), true).is_some());
        }
        assert!(state.club(word(ITALY, 1), true).is_none(), "full");
        assert_eq!(state.clubs.len(), CLUBS);
        assert!(state.club(0x0001, true).is_some(), "kept already");
    }

    #[test]
    fn a_club_s_coefficient_is_its_5_seasons_at_least_a_fifth_of_its_association_s() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        assert_eq!(
            state.club_coefficient(&world, word(ENGLAND, 1)),
            0,
            "not made"
        );
        assert!(state.ok(&world, 0));
        // England: 5 seasons of 8000 / 625 = 64; its club 1: 5 seasons of 20 = 100.
        assert_eq!(state.club_coefficient(&world, word(ENGLAND, 1)), 100);
        assert_eq!(state.club_coefficient(&world, word(SECOND, 0)), 64);
        assert_eq!(state.club_coefficient(&world, word(ITALY, 0)), 80);
        let associations = world.associations().expect("a world of coefficients");
        for team in [word(ENGLAND, 1), word(SECOND, 0), word(ITALY, 0)] {
            assert_eq!(
                state.coefficient_by(&associations, team),
                state.club_coefficient(&world, team)
            );
        }
        let off = CoefWorld {
            phases: false,
            ..world
        };
        assert_eq!(off.associations(), None);
    }

    #[test]
    fn a_pot_key_is_the_coefficient_then_the_squad_s_value() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        let holder = word(ITALY, 7);
        let off = CoefWorld {
            seeds: None,
            ..world
        };
        assert_eq!(state.pot_key(&off, (0, holder), 5000, holder), 5000);
        assert_eq!(state.pot_key(&world, (3, holder), 5000, holder), 5000);
        assert_eq!(state.pot_key(&world, (0, holder), 5000, holder), HOLDER_KEY);
        assert_eq!(
            state.pot_key(&world, (1, holder), 5000, holder),
            80 << KEY_SHIFT | KEY_VALUE_MAX,
            "the holder first in the Champions League alone"
        );
        assert_eq!(
            state.pot_key(&world, (2, word(ENGLAND, 1)), 7, holder),
            100 << KEY_SHIFT | 7
        );
    }

    #[test]
    fn an_association_s_rank_is_its_place_from_1() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        assert_eq!(
            state.association_rank(&world, TeamFileNumber(ITALY)),
            1,
            "made from the seeds first, not a tie in the pack's order"
        );
        assert_eq!(state.init, 1);
        assert_eq!(state.association_rank(&world, TeamFileNumber(ITALY)), 1);
        assert_eq!(state.association_rank(&world, TeamFileNumber(ENGLAND)), 2);
        assert_eq!(state.association_rank(&world, TeamFileNumber(0)), 0);
        let off = CoefWorld {
            phases: false,
            ..world
        };
        assert_eq!(state.association_rank(&off, TeamFileNumber(ITALY)), 0);
        let mut unmade = Coefficients::new();
        assert_eq!(unmade.association_rank(&off, TeamFileNumber(ITALY)), 0);
        assert_eq!(unmade.init, 0, "none made off a world without coefficients");
    }
}
