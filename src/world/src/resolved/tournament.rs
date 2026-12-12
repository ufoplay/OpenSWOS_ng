//! A tournament of a world, resolved from the world's data (docs/PLAN.md M5 #4d2): what
//! [`start_tournament`](openswos_competition::tournament::start_tournament) takes, as upstream's `InitDIYLeagueFromRecord`
//! finds it for a record: its name (the record's first, else the world's default), the
//! country's adjective before it unless it is a national teams' competition, the resets'
//! names, the suspensions' track, the world's own draw for it and whether its groups may be
//! odd.

use openswos_common::TeamFileNumber;

use crate::{CompetitionRef, Source, TournamentRef, World};
use openswos_competition::league::split::Split;
use openswos_competition::league_phase::PhaseContests;
use openswos_competition::running::TeamBytes;
use openswos_competition::start::Pitch;
use openswos_competition::tournament::{
    OwnDraws, RecordError, ResetNames, SeedRoom, TournamentRecord, TournamentStart,
};

/// A world's tournament, with what the world resolves for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldTournament {
    /// The record.
    record: TournamentRecord,
    /// Its name.
    name: Vec<u8>,
    /// The country's adjective before it.
    prefix: Option<Vec<u8>>,
    /// The names the tournament's, a league's and a cup's resets write first.
    reset_names: [Vec<u8>; 3],
    /// Whether its suspensions are the continental track's.
    continental: bool,
    /// The world's tournaments' own draws.
    own_draws: OwnDraws,
    /// Whether its groups may hold an odd number of teams.
    odd_groups: bool,
    /// The world's splits, which its stages' sorts run.
    splits: Vec<Split>,
    /// The contests the world plays as league phases.
    phases: PhaseContests,
}

impl WorldTournament {
    /// `competition`, played from `source`, in `world`.
    ///
    /// The name is the record's first when its name table has one, else the world's default
    /// tournament name (upstream `comp_name_table`, `_aLeague_1`). The country's adjective
    /// comes before it unless it is a national teams' competition ([`World::name_prefix`]).
    ///
    /// # Errors
    ///
    /// [`RecordError`] when the competition is no tournament, or states more stages, round
    /// rules or seeds than its record holds.
    pub fn resolve(
        world: &World,
        competition: CompetitionRef,
        source: Source,
    ) -> Result<Self, RecordError> {
        let tournament = match competition {
            CompetitionRef::Tournament(tournament) => world.tournament(tournament),
            CompetitionRef::League(_) | CompetitionRef::Cup(_) | CompetitionRef::Playoff(_) => {
                let id = world.competition_id(competition).as_str().to_owned();
                return Err(RecordError::NotATournament(id));
            }
        };
        let seeds: Vec<[u8; 2]> = tournament
            .seeds
            .iter()
            .map(|seed| seed.to_bytes())
            .collect();
        let room = if world
            .league_phases()
            .format(tournament.record.comp.comp_id.byte())
            .is_some()
        {
            SeedRoom::LeaguePhase
        } else {
            SeedRoom::Tournament
        };
        let record = TournamentRecord::from_tournament(&tournament.record, &seeds, room)?;
        let texts = world.texts();
        let name = match tournament.names.first() {
            Some(Some(name)) => name.clone(),
            Some(None) | None => texts.tournament_name().to_vec(),
        };
        Ok(Self {
            record,
            name,
            prefix: world.name_prefix(competition, source).map(<[u8]>::to_vec),
            reset_names: [
                texts.tournament_reset_name().to_vec(),
                texts.league_reset_name().to_vec(),
                texts.cup_reset_name().to_vec(),
            ],
            continental: world.is_continental(competition, source),
            own_draws: world.own_draws().clone(),
            odd_groups: world.odd_tournament_groups(),
            splits: world.splits().to_vec(),
            phases: world.league_phases().clone(),
        })
    }

    /// A world's component's contest of record `record` and name `name`, written over the
    /// record of `template` (upstream src/states.c `make_contest`'s `s_state`, src/conti_season.c
    /// `make_main`'s `s_groups`; records in no class): its template's country's adjective before
    /// its name (none for none, `team_number` -1), the resets' names, its suspensions' track the
    /// continental one when `continental` (upstream `continental_record`'s ids).
    #[must_use]
    pub fn written_over(
        world: &World,
        template: TournamentRef,
        record: TournamentRecord,
        (name, continental): (&[u8], bool),
    ) -> Self {
        let header = &world.tournament(template).record.comp;
        let texts = world.texts();
        Self {
            record,
            name: name.to_vec(),
            prefix: world
                .adjective(TeamFileNumber(header.team_number.byte()))
                .map(<[u8]>::to_vec),
            reset_names: [
                texts.tournament_reset_name().to_vec(),
                texts.league_reset_name().to_vec(),
                texts.cup_reset_name().to_vec(),
            ],
            continental,
            own_draws: world.own_draws().clone(),
            odd_groups: world.odd_tournament_groups(),
            splits: world.splits().to_vec(),
            phases: world.league_phases().clone(),
        }
    }

    /// The tournament with its header's country `country` in its template's stead: that
    /// country's adjective before its name (none for none).
    #[must_use]
    pub fn with_country(mut self, world: &World, country: u8) -> Self {
        self.prefix = world.adjective(TeamFileNumber(country)).map(<[u8]>::to_vec);
        self
    }

    /// Its record.
    #[must_use]
    pub fn record(&self) -> &TournamentRecord {
        &self.record
    }

    /// The tournament with the seed list `seeds` in its record's stead (a career copy's, which
    /// the career keeps: upstream's copy's `teamSeedList`), its record's room padded with none
    /// (`[0, 0]`), what is past the room left out.
    #[must_use]
    pub fn with_seeds(mut self, seeds: &[TeamBytes]) -> Self {
        let room = self.record.seeds.len();
        let mut list = vec![[0; 2]; room];
        let count = seeds.len().min(room);
        list[..count].copy_from_slice(&seeds[..count]);
        self.record.seeds = list;
        self
    }

    /// What [`start_tournament`](openswos_competition::tournament::start_tournament) takes for it, on the session's
    /// `pitch`.
    #[must_use]
    pub fn start(&self, pitch: Pitch) -> TournamentStart<'_> {
        let [tournament, league, cup] = &self.reset_names;
        TournamentStart {
            record: &self.record,
            name: &self.name,
            prefix: self.prefix.as_deref(),
            reset_names: ResetNames {
                tournament,
                league,
                cup,
            },
            continental: self.continental,
            own_draws: &self.own_draws,
            odd_groups: self.odd_groups,
            splits: &self.splits,
            phases: &self.phases,
            pitch,
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource as rules_file;

    use super::*;
    use crate::fixture::{package, package_with};

    fn resolved(world: &World, id: &str, source: Source) -> Result<WorldTournament, RecordError> {
        let competition = world
            .competition(&SymbolId(id.to_owned()))
            .expect("a competition");
        WorldTournament::resolve(world, competition, source)
    }

    #[test]
    fn a_tournament_takes_its_name_its_seeds_and_the_world_s_texts() {
        let world = World::from_package(&package()).expect("a valid world");
        let tournament = resolved(&world, "_euroCup", Source::Record).expect("resolved");
        let start = tournament.start(Pitch::Seasonal);
        assert_eq!(start.name, b"EUROPEAN CHAMPIONS' CUP");
        assert_eq!(start.prefix, None, "a record of no country");
        assert_eq!(start.reset_names.tournament, b"DIY TOURNAMENT");
        assert_eq!(start.reset_names.league, b"DIY LEAGUE");
        assert_eq!(start.reset_names.cup, b"DIY CUP");
        assert!(start.continental);
        assert_eq!(start.own_draws, &OwnDraws::none());
        assert!(!start.odd_groups, "the small world refuses them");
        // TIRANA, Albania's first club.
        assert_eq!(&start.record.seeds[..2], &[[0, 0], [0, 0]]);
        assert_eq!(start.record.stage(0)[0], 2);
    }

    #[test]
    fn a_tournament_without_names_takes_the_default_and_its_own_draw() {
        let mut package = package_with(&[(
            "tournaments.json",
            r#""name": ["_aEuropeanChampi_1", "_aEuropeanCup"]"#,
            r#""name": []"#,
        )]);
        package
            .rules
            .draws
            .as_mut()
            .expect("the draws")
            .own_draws
            .push(rules_file::OwnDraw {
                competitions: vec![SymbolId("_euroCup".to_owned())],
                ranking: rules_file::Ranking::ByPlace,
                stages: vec![rules_file::StageDraw::Keep(16)],
            });
        let world = World::from_package(&package).expect("a valid world");
        let tournament = resolved(&world, "_euroCup", Source::CareerCopy).expect("resolved");
        assert_eq!(tournament.name, b"LEAGUE");
        let start = tournament.start(Pitch::Seasonal);
        let own_draw = start
            .own_draws
            .of(start.record.comp_id)
            .expect("its own draw");
        assert_eq!(
            own_draw.stage(0),
            &openswos_competition::tournament::StageDraw::Keep(16)
        );
        assert_eq!(start.stage_rules().own_draws, start.own_draws);
        assert!(tournament.continental, "its copy too");
    }

    #[test]
    fn a_career_copys_list_seeds_it_in_its_records_room() {
        let world = World::from_package(&package()).expect("a valid world");
        let tournament = resolved(&world, "_euroCup", Source::CareerCopy).expect("resolved");
        let room = tournament.record.seeds.len();
        let seeds = tournament.with_seeds(&[[8, 1], [0, 2]]);
        let start = seeds.start(Pitch::Seasonal);
        assert_eq!(start.record.seeds.len(), room, "its room");
        assert_eq!(&start.record.seeds[..3], &[[8, 1], [0, 2], [0, 0]]);
        let past = vec![[8, 3]; room + 1];
        let tournament = resolved(&world, "_euroCup", Source::CareerCopy).expect("resolved");
        assert_eq!(tournament.with_seeds(&past).record.seeds, past[..room]);
    }

    #[test]
    fn only_a_tournament_is_resolved() {
        let world = World::from_package(&package()).expect("a valid world");
        for id in ["_albanianLeague", "_albanianCup", "_div1Playoffs"] {
            assert_eq!(
                resolved(&world, id, Source::Record),
                Err(RecordError::NotATournament(id.to_owned())),
                "{id}"
            );
        }
    }
}
