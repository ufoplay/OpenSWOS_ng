//! The career club's contest written into the career's slot 4 (docs/PLAN.md M8 #6i8; upstream
//! src/world_playoff.c `put_in_slot4`, `k_slot4`), a contest of groups into the European cups'
//! slot (#6i9: `groups_playoff`'s slot write, `WorldPlayoff_GroupsRecord`): built at the
//! league's end ([`PlayoffState::career_league_ended`]) or at the calendar's advance
//! ([`PlayoffState::advance`]), its record ([`PlayoffState::record`]) set into the slot as a
//! world's cup's tie is ([`write_slot_cup`](super::slot_cups::write_slot_cup)), its first round
//! laid out once the slot is loaded.
//!
//! The play-offs' slot then holds no play-off of the league's: upstream clears its link
//! (`_diyCompetitionTablePtr`), so the league's end rebuilds none; the session's holders say so
//! (the slot's holder another contest).
//!
//! [`PlayoffState::career_league_ended`]: openswos_competition::world_playoff::PlayoffState::career_league_ended
//! [`PlayoffState::advance`]: openswos_competition::world_playoff::PlayoffState::advance
//! [`PlayoffState::record`]: openswos_competition::world_playoff::PlayoffState::record

use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use thiserror::Error;

use super::auto_advance::Running;
use super::euro_slot::{BuiltContest, EuroContest, EuroSlotError, into_euro_slot};
use super::from_record::{FromRecord, RecordStart};
use super::match_stats::Game;
use super::new_season::Placing;
use super::play_offs::fill_play_offs;
use super::retired_rows::HeldNames;
use super::season_end::Quaternary;
use super::season_start::{SlotStart, StartPlay, retire_earlier, set_slot};
use super::selection::Spec;
use super::slot_cups::SlotCupError;
use super::slots::CareerSlot;
use super::state::CareerState;
use super::team_file::TeamFiles;
use openswos_competition::running::RunningCompetition;
use openswos_competition::start::Pitch;
use openswos_competition::tournament::{
    RecordError as TournamentRecordError, SeedRoom, TournamentRecord, TournamentState,
};
use openswos_competition::world_playoff::{ContestRecord, GroupsRecord, PlayOff};
use openswos_world::WorldKnockout;
use openswos_world::{TournamentRef, World};

/// The European cups' slot's index of a world's contest of groups (`GROUPS_INDEX`).
pub const GROUPS_INDEX: u16 = 9;

/// Why a contest of groups is not set into the European cups' slot.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GroupsSlotError {
    /// The world names no tournament a contest of groups is written over.
    #[error("the world names no tournament a contest of groups is written over")]
    NoTemplate,
    /// The template's record is no tournament's.
    #[error(transparent)]
    Template(#[from] TournamentRecordError),
    /// The slot's write.
    #[error(transparent)]
    Slot(#[from] EuroSlotError),
}

/// The tournament `world`'s contests of groups are written over and its record (upstream's
/// `*t = _euroCup`, its seeds as its file lists them).
///
/// # Errors
///
/// [`GroupsSlotError::NoTemplate`] for a world of none; [`GroupsSlotError::Template`] for a
/// record past a tournament's.
pub fn groups_template(
    world: &World,
) -> Result<(TournamentRef, TournamentRecord), GroupsSlotError> {
    let template = world
        .playoff_groups_template()
        .ok_or(GroupsSlotError::NoTemplate)?;
    let tournament = world.tournament(template);
    let seeds: Vec<[u8; 2]> = tournament
        .seeds
        .iter()
        .map(|seed| seed.to_bytes())
        .collect();
    let record =
        TournamentRecord::from_tournament(&tournament.record, &seeds, SeedRoom::Tournament)?;
    Ok((template, record))
}

/// A contest of groups' record `groups` as the European cups' slot takes it: written over the
/// world's `template`, named by its long name (its short one kept), the league's country before
/// it, its suspensions the league's track (no continental id).
#[must_use]
pub(crate) fn groups_contest(template: TournamentRef, groups: &GroupsRecord) -> BuiltContest {
    let [name, short] = &groups.names;
    BuiltContest::Tournament {
        record: groups.record.clone(),
        template,
        name: name.clone(),
        short: short.clone(),
        continental: false,
        country: Some(groups.country),
    }
}

/// The career club's contest of groups `groups` (its state's record,
/// [`PlayoffState::groups_record`] over the world's [`groups_template`]) into the European cups'
/// slot (`groups_playoff`'s `Career_SelectEuroCupSlotIfTeamParticipates(groups_record(),
/// GROUPS_INDEX)`, [`into_euro_slot`]): the slot's entries retired, the contest set with its
/// index when the club is among its clubs. The contest the slot plays now, none when the club
/// is not among them.
///
/// [`PlayoffState::groups_record`]: openswos_competition::world_playoff::PlayoffState::groups_record
///
/// # Errors
///
/// [`GroupsSlotError`]'s; the state is left part changed, as upstream's halts leave it.
pub(crate) fn write_groups<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (template, groups): (TournamentRef, &GroupsRecord),
    rng: &mut Rng,
) -> Result<Option<Quaternary>, GroupsSlotError> {
    let built = groups_contest(template, groups);
    Ok(into_euro_slot(
        state,
        playing,
        placing,
        (EuroContest::Built(&built), GROUPS_INDEX),
        rng,
    )?)
}

/// The career club's contest (the career's), of record `record` (its state's,
/// [`PlayoffState::record`]) and play-off `play_off`, written into slot 4 in `world`, on the
/// session's `pitch`, played with `play` (`running`: the career's teams held as in an automatic
/// advance, a career's `game`): the slot's earlier contest's entries retired, the record set
/// into the slot ([`set_slot`]: its cup's places the career club), then its clubs selected into
/// it, the slot loaded and the contest's first round laid out ([`PlayoffState::first_round`],
/// its places into the session's `s_pairs`), its round to come in the calendar
/// (`fill_play_offs`, the slot's menu states the league's).
///
/// [`PlayoffState::record`]: openswos_competition::world_playoff::PlayoffState::record
/// [`PlayoffState::first_round`]: openswos_competition::world_playoff::PlayoffState::first_round
///
/// # Errors
///
/// [`SlotCupError`]'s; the state is left part changed, as upstream's halts leave it.
pub(crate) fn write_contest<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (world, pitch): (&World, Pitch),
    (play, running, game): (&mut StartPlay<'_, '_, F, S>, Running, Game),
    (record, play_off): (&ContestRecord, &PlayOff<'_>),
    rng: &mut Rng,
) -> Result<(), SlotCupError> {
    let resolved = WorldKnockout::contest(world, record);
    let start = resolved.start(pitch);
    let [long, short] = &record.names;
    let names = HeldNames::of_pair(long, short);
    let contest = (record.record.comp_id, CompetitionType::Cup);
    retire_earlier(state, CareerSlot::Diy, contest, &names)?;
    set_slot(
        state,
        (&mut *competition, &mut *tournament),
        &SlotStart {
            slot: CareerSlot::Diy,
            record: &FromRecord {
                start: RecordStart::Cup(&start),
                spec: Spec::Listed(&record.teams),
                comp_id: record.record.comp_id,
            },
            names: Some(&names),
            division: 0,
            selected: false,
            state_contest: false,
        },
        (&mut *play, game),
        rng,
    )?;
    let buffer = CareerSlot::Diy.buffer(state)?;
    fill_play_offs(
        state,
        (competition, tournament),
        (buffer, &record.teams),
        &mut *play.play,
        (running, game),
        rng,
        |state, competition| {
            let parts = &mut state.world;
            parts
                .play_off
                .first_round(competition, play_off, &mut parts.session.pairs);
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play_offs::tests::{LINKS, with_world};
    use crate::roster::tests::career;
    use crate::round_names::engine_names;
    use crate::season_end::tests::world;
    use crate::season_start::SeasonStartError;
    use crate::slots::SlotError;
    use openswos_competition::cup::CupRecord;
    use openswos_competition::world_playoff::{ContestKind, PlayoffState};
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world::CompetitionRef;
    use openswos_world_rules_resource::{ContestNames, LeaguePlayoffs, PlayoffContests};

    /// A contest of the upper tier's play-out.
    fn record() -> ContestRecord {
        ContestRecord {
            record: CupRecord {
                comp_id: 200,
                begin_month: 60,
                end_month: 61,
                seed_reorder: 1,
                num_rounds_override: 0,
                teams: 2,
                away_goals_mode: 0,
                substitutes: 0x33,
                round_string_base: 1,
                round_rules: vec![0x80, 0, 0, 0, 0, 0],
            },
            names: ["PLAY-OUT SERIE B".to_owned(), "PLAY-OUT".to_owned()],
            country: 8,
            teams: vec![0x0800, 0x0801],
        }
    }

    #[test]
    fn a_career_of_no_slot_4_takes_no_contest() {
        let world = world(LINKS, true);
        let mut state = career();
        state.world.play_off = PlayoffState {
            kind: Some(ContestKind::UpperPlayOut),
            count: 2,
            ..PlayoffState::default()
        };
        let before = state.clone();
        let play_off = PlayOff {
            knockout_id: 200,
            groups_id: 248,
            preliminary: "",
            spec: None,
            round_names: None,
            then: None,
        };
        let written = with_world(&world, |play_offs| {
            let mut play = StartPlay {
                play: &mut *play_offs.play,
                round_names: &engine_names,
            };
            write_contest(
                &mut state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                (&world, Pitch::Seasonal),
                (&mut play, Running::default(), Game::Career),
                (&record(), &play_off),
                &mut Rng::default(),
            )
        });
        assert_eq!(
            written,
            Err(SlotCupError::Start(SeasonStartError::Slot(SlotError::Len(
                0
            ))))
        );
        assert_eq!(state, before, "no first round laid out");
    }

    /// The fixture's world, its play-offs' contests of groups written over `_euroCup`.
    fn groups_world() -> World {
        let mut package = openswos_world::fixture::package();
        package.rules.league_playoffs = Some(LeaguePlayoffs {
            leagues: Vec::new(),
            contests: Some(PlayoffContests {
                knockout_id: 200,
                groups_id: 248,
                groups_template: SymbolId("_euroCup".to_owned()),
                default_names: names(),
                group_play_out: names(),
                group_placement: names(),
                upper_play_out: names(),
                upper_play_off: names(),
                lower_play_off: names(),
                preliminary_round: "PRELIMINARY ROUND".to_owned(),
            }),
        });
        World::from_package(&package).expect("a valid world")
    }

    /// A contest's names.
    fn names() -> ContestNames {
        ContestNames {
            name: "PLAY-OFF".to_owned(),
            short: "PLAY-OFF".to_owned(),
        }
    }

    #[test]
    fn a_contest_of_groups_is_written_over_the_world_s_template() {
        assert_eq!(
            groups_template(&world(LINKS, true)).map(|_| ()),
            Err(GroupsSlotError::NoTemplate)
        );
        let world = groups_world();
        let (template, record) = groups_template(&world).expect("its template");
        assert_eq!(
            world.competition(&SymbolId("_euroCup".to_owned())),
            Some(CompetitionRef::Tournament(template))
        );
        assert_eq!(record.seeds.len(), openswos_competition::tournament::SEEDS);
        let groups = GroupsRecord {
            record: record.clone(),
            country: 8,
            names: ["POULE SCUDETTO".to_owned(), "POULE".to_owned()],
        };
        assert_eq!(
            groups_contest(template, &groups),
            BuiltContest::Tournament {
                record,
                template,
                name: "POULE SCUDETTO".to_owned(),
                short: "POULE".to_owned(),
                continental: false,
                country: Some(8),
            }
        );
    }
}
