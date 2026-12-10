//! A division's promotion play-offs in the career (docs/PLAN.md M7 #8l1; upstream
//! src/career_init.c `slot4_link`, src/diy_competition.c
//! `DIY_RebuildCompetitionAndTeamSelectionCaches`, `DIY_UpdateCompetitionProgressOrAdvanceSlot`):
//! the career's division's play-off and the link of its teams, as the world gives them; at the
//! league's end, the play-off's teams (each its division's qualified team: the career's league's
//! own, another's advanced from its record) selected into its slot, its round to come in the
//! calendar, its slot stored with the league's menu states.

use openswos_rng::Rng;
use thiserror::Error;

use super::auto_advance::{Running, Show};
use super::calendar::{CalendarError, record_bracket, record_league, reset_progress};
use super::from_record::{
    CareerLoads, FromRecord, FromRecordError, Held, RecordPlay, RecordStart, advance_from_record,
};
use super::match_stats::Game;
use super::selection::{Selecting, SelectionError, Spec, select_teams};
use super::slots::{CareerSlot, SlotError};
use super::state::{CareerState, CareerStateError};
use super::team_file::TeamFiles;
use crate::competition::cup::{StartError, identities};
use crate::competition::league::{Components, LeagueRules, WorldDivision};
use crate::competition::running::RunningCompetition;
use crate::competition::slot::SlotBuffer;
use crate::competition::start::Pitch;
use crate::competition::tournament::TournamentState;
use crate::world::{CompetitionRef, LeagueBlock, LeagueLink, LeagueRef, PlayoffRef, Source, World};

/// The divisions with a play-off of their own (upstream's switch): the second, the third, the
/// fourth.
const SECOND: u16 = 1;

/// See [`SECOND`].
const THIRD: u16 = 2;

/// See [`SECOND`].
const FOURTH: u16 = 3;

/// A link record's bytes: its division (a big-endian long), its team's index (another).
const LONG: usize = 4;

/// A competition's type word: a league's, a cup's (any other a tournament's).
const LEAGUE: i16 = 0;

/// See [`LEAGUE`].
const CUP: i16 = 1;

/// The career's division's play-off and its teams' link (upstream's `_diyCompetitionPtr`,
/// `_diyCompetitionTablePtr`).
#[derive(Debug, Clone, Copy)]
pub struct PlayoffLink<'w> {
    /// The play-off.
    pub playoff: PlayoffRef,
    /// The block whose leagues' records name its teams.
    pub block: &'w LeagueBlock,
}

/// The play-off of division `division` of the career's league `league` (`slot4_link`): none
/// for a league the world plays none of (`World::promotion_play_offs`; upstream's English league
/// alone) or a division of no qualification link; the second division's the league's own (its
/// first link a play-off, its second the block), the third's the block's play-off (its next the
/// block), the fourth's the next block's; none past them.
#[must_use]
pub fn slot4_link(world: &World, league: LeagueRef, division: u16) -> Option<PlayoffLink<'_>> {
    if !world.promotion_play_offs(league) {
        return None;
    }
    let league_record = world.league(league);
    let link = league_record
        .record
        .divisions
        .get(usize::from(division))?
        .qualifier_link_offset
        .byte();
    if link == 0 {
        return None;
    }
    let links = league_record.playoff_links.as_deref()?;
    let Some(Some(LeagueLink::Block(first))) = links.get(1) else {
        return None;
    };
    let block = |hops: u16| -> Option<&LeagueBlock> {
        let mut block = world.league_block(*first);
        for _ in 0..hops {
            block = world.league_block(block.next?);
        }
        Some(block)
    };
    match division {
        SECOND => {
            let Some(Some(LeagueLink::Playoff(playoff))) = links.first() else {
                return None;
            };
            Some(PlayoffLink {
                playoff: *playoff,
                block: block(0)?,
            })
        }
        THIRD | FOURTH => Some(PlayoffLink {
            playoff: block(division - THIRD)?.playoffs?,
            block: block(division - SECOND)?,
        }),
        _ => None,
    }
}

/// Why the play-offs' caches cannot be rebuilt as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayOffsError {
    /// A slot of the career's.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// The play-off's teams' selection.
    #[error(transparent)]
    Selection(#[from] SelectionError),
    /// Another division advanced from its record.
    #[error(transparent)]
    FromRecord(#[from] FromRecordError),
    /// The calendar.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The play-off's teams' identities.
    #[error(transparent)]
    Start(#[from] StartError),
    /// The parked selection.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// A team past its block's records or of no league (upstream reads past them).
    #[error("a play-off's team {0} past its link")]
    Link(usize),
    /// A qualified team's index past the competition's table.
    #[error("a qualified team's index {0} past the table")]
    Qualified(usize),
    /// A division the world does not resolve.
    #[error("a division of no record")]
    Record,
}

/// What the rebuild plays with: the world, the career's league (its current competition), the
/// session's pitch, the records' play, whether a competition is named the friendly.
pub struct PlayOffsWorld<'a, 'p, F, S> {
    /// The world.
    pub world: &'a World,
    /// The career's league.
    pub league: LeagueRef,
    /// The session's pitch.
    pub pitch: Pitch,
    /// The records' play.
    pub play: &'a mut RecordPlay<'p, F, S>,
    /// Whether a competition's name is the friendly's.
    pub friendly: &'a dyn Fn(&RunningCompetition) -> bool,
}

/// A link record's division and its team's index (its two big-endian longs).
fn record_of(block: &LeagueBlock, at: usize) -> Option<(Option<LeagueRef>, u32, u32)> {
    let record = block.leagues.get(at)?;
    let bytes: Vec<u8> = record.link_params.iter().map(|byte| byte.byte()).collect();
    let long = |from: usize| -> Option<u32> {
        let bytes: [u8; LONG] = bytes.get(from..from + LONG)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    Some((record.league, long(0)?, long(LONG)?))
}

/// The qualified team at `index` of `competition`'s table (`qualifiedTeamsByDivision`).
fn qualified(competition: &RunningCompetition, index: u32) -> Result<u16, PlayOffsError> {
    let index = usize::try_from(index).map_err(|_| PlayOffsError::Qualified(usize::MAX))?;
    if !RunningCompetition::has_qualified_team_by_division(index) {
        return Err(PlayOffsError::Qualified(index));
    }
    Ok(competition.qualified_team_by_division(index))
}

/// The play-offs' caches rebuilt at the league's end (`DIY_RebuildCompetitionAndTeamSelectionCaches`):
/// none of a division of no play-off ([`slot4_link`]); its slot's teams (its count) each the
/// qualified team its link's record names, the league's own division's from the league's slot,
/// another's from the competition it is advanced to (`Career_AutoAdvanceInternationalCompetitionFixtures`,
/// an international advance, the selection parked meanwhile), selected into the play-off's slot
/// (`AppendTeamsToSelectionFromTmdOrTeamFile`, upstream's words read big-endian); the slot
/// loaded, its teams' identities (`DIY_BuildTeamSelectionPointerCache`), its matches to come in
/// the calendar ([`progress`]), the slot stored, marked updated, its menu states the league's.
///
/// # Errors
///
/// [`PlayOffsError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn rebuild_play_offs<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    world: &mut PlayOffsWorld<'_, '_, F, S>,
    (results, running, game): (&mut R, Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), PlayOffsError> {
    let division = state.scalars.current_division_index;
    let Some(link) = slot4_link(world.world, world.league, division) else {
        return Ok(());
    };
    let buffer = CareerSlot::Diy.buffer(state)?;
    let count = buffer.tournament().num_teams();
    let primary = CareerSlot::Primary.buffer(state)?.competition();
    let mut words = Vec::new();
    for at in 0..usize::try_from(count).unwrap_or(0) {
        let (league, record_division, index) =
            record_of(link.block, at).ok_or(PlayOffsError::Link(at))?;
        let league = league.ok_or(PlayOffsError::Link(at))?;
        let [_, _, high, low] = record_division.to_be_bytes();
        let record_division = u16::from_be_bytes([high, low]);
        if league == world.league && record_division == division {
            words.push(qualified(&primary, index)?);
            continue;
        }
        state.park_selected();
        advance_division(
            state,
            (&mut *competition, &mut *tournament),
            (&mut *world, league, record_division),
            (&mut *results, running, game),
            &mut *show,
            rng,
        )?;
        state.restore_selected()?;
        words.push(qualified(competition, index)?);
    }
    let teams: Vec<u16> = words.iter().map(|word| word.swap_bytes()).collect();
    fill_play_offs(
        state,
        (competition, tournament),
        (buffer, &teams),
        (&mut *world.play, world.friendly),
        (running, game),
        rng,
        |_| {},
    )
}

/// The play-offs' slot's cup's teams `teams` (`{file, ordinal}` words, the file high) selected
/// into its buffer `buffer` (`AppendTeamsToSelectionFromTmdOrTeamFile` over its `cupTeamIds`),
/// the slot loaded and `made` over it (the career club's contest's first round:
/// `first_round`), its teams' identities (`DIY_BuildTeamSelectionPointerCache`), its matches to
/// come in the calendar ([`progress`]), the slot stored, marked updated, its menu states the
/// league's: the rebuild's at the league's end, a world's cup's tie's or the career club's
/// contest's built into the slot.
///
/// # Errors
///
/// [`PlayOffsError`]'s; the state is left part changed, as upstream's halts leave it.
pub(crate) fn fill_play_offs<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (mut buffer, teams): (SlotBuffer, &[u16]),
    (play, friendly): (&mut RecordPlay<'_, F, S>, Friendly<'_>),
    (running, game): (Running, Game),
    rng: &mut Rng,
    made: impl FnOnce(&mut RunningCompetition),
) -> Result<(), PlayOffsError> {
    let selecting = Selecting {
        game,
        loaded: state.scalars.career_loaded_flag != 0,
        auto_advance: running.career,
    };
    let numbers = select_teams(
        state,
        (play.reader, play.selection),
        Spec::Listed(teams),
        selecting,
        rng,
    )?;
    for (place, number) in numbers.iter().enumerate() {
        buffer.set_cup_team(place, number.to_be_bytes());
    }
    buffer.load(competition, tournament);
    made(competition);
    let held = Held::new(state, running.career);
    identities(competition, &|bytes| held.loaded(bytes))?;
    let kind = competition.competition_type();
    progress(
        state,
        (&mut *competition, &*tournament),
        kind,
        (&mut *play, &held, friendly),
    )?;
    buffer.store(competition, tournament);
    let league = CareerSlot::Primary.buffer(state)?.tournament();
    buffer.set_slot_states([
        league.slot_state_a(),
        league.slot_state_b(),
        league.slot_state_c(),
    ]);
    CareerSlot::Diy.store(state, &buffer);
    state.scalars.competition_slot_updated_flag = 1;
    Ok(())
}

/// Division `division` of `league` advanced from its record, an international advance
/// (`Career_AutoAdvanceInternationalCompetitionFixtures`).
fn advance_division<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    (world, league, division): (&mut PlayOffsWorld<'_, '_, F, S>, LeagueRef, u16),
    (results, running, game): (&mut R, Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), PlayOffsError> {
    let index = usize::from(division);
    let record = &world.world.league(league).record;
    let teams = record
        .divisions
        .get(index)
        .ok_or(PlayOffsError::Record)?
        .teams
        .byte();
    let resolved = WorldDivision::resolve(
        world.world,
        CompetitionRef::League(league),
        Source::Record,
        index,
    )
    .map_err(|_| PlayOffsError::Record)?;
    let start = resolved.start(world.pitch);
    let [division_byte, _] = division.to_le_bytes();
    let from = FromRecord {
        start: RecordStart::Division(&start),
        spec: Spec::Division {
            file: record.comp.team_number.byte(),
            division: division_byte,
            teams: i16::from(teams.cast_signed()),
        },
        comp_id: record.comp.comp_id.byte(),
    };
    let international = Running {
        international: true,
        ..running
    };
    advance_from_record(
        state,
        playing,
        (&from, &mut *world.play),
        (results, international, game),
        show,
        rng,
    )?;
    Ok(())
}

/// Whether a competition's name is the friendly's.
pub(crate) type Friendly<'a> = &'a dyn Fn(&RunningCompetition) -> bool;

/// The competition's matches to come in the calendar (`DIY_UpdateCompetitionProgressOrAdvanceSlot`),
/// by its block's type word `kind`: a league's fixtures ([`record_league`]), a cup's round
/// ([`record_bracket`]); a tournament's current stage at its first round's start: a knockout's
/// round, a league's fixtures (its progress reset after, [`reset_progress`]).
///
/// # Errors
///
/// [`CalendarError`]'s for a record of upstream's halts or past the calendar's bytes.
pub(crate) fn progress<F, S>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &TournamentState),
    kind: i16,
    (play, held, friendly): (&mut RecordPlay<'_, F, S>, &Held, Friendly<'_>),
) -> Result<(), CalendarError> {
    let size = u8::try_from(competition.total_matches_in_round()).ok();
    let schedule = size.and_then(|size| (play.schedule)(size));
    let rules = LeagueRules {
        schedule: schedule.as_ref(),
        splits: play.splits,
        phases: play.phases,
    };
    let friendly = friendly(competition);
    match kind {
        LEAGUE => record_league(
            state,
            (competition, tournament),
            (
                &rules,
                &mut Components {
                    split: &mut *play.split,
                    phase: &mut *play.host,
                },
                held,
            ),
            friendly,
        )?,
        CUP => record_bracket(state, competition, tournament)?,
        _ => {
            if tournament.current_round_index() != 0 {
                return Ok(());
            }
            let stage = usize::try_from(tournament.round_complete())
                .ok()
                .filter(|&stage| TournamentState::has_slot(stage))
                .ok_or(CalendarError::Past)?;
            if tournament.slot_is_league_format(stage) == 0 {
                record_bracket(state, competition, tournament)?;
            } else {
                record_league(
                    state,
                    (competition, tournament),
                    (
                        &rules,
                        &mut Components {
                            split: &mut *play.split,
                            phase: &mut *play.host,
                        },
                        held,
                    ),
                    friendly,
                )?;
                reset_progress(competition);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::career::auto_advance::tests::{HomeWins, NO_PHASES, Quiet};
    use crate::career::roster::tests::{career, numbering};
    use crate::career::season_end::tests::{england, playoff, world};
    use crate::career::selection::SelectionWorld;
    use crate::career::team_file::TeamReader;
    use crate::competition::cup::NoComponents;
    use crate::competition::league::split::SplitState;
    use crate::competition::schedule::Schedules;
    use crate::competition::slot::SLOT_LEN;
    use crate::competition::team_pool::TeamPools;
    use crate::sim::{RECORD_LEN, Squads};

    /// The small world's divisions' links' offsets: the first none.
    pub(crate) const LINKS: [i16; 4] = [0, 46, 120, -62];

    /// A play-off's teams past its block's records.
    const PAST_BLOCK: i16 = 5;

    /// The play-offs' slot's byte.
    const PLAY_OFFS: u8 = 4;

    /// A team record's controls' offset.
    const CONTROLS_AT: usize = 4;

    /// A calendar entry's matches' offset.
    const TOTAL_AT: usize = 5;

    /// A world of no team file.
    pub(crate) struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    #[test]
    fn the_second_third_and_fourth_divisions_link_their_play_offs() {
        let world = world(LINKS, true);
        let league = england(&world);
        assert!(
            slot4_link(&world, league, 0).is_none(),
            "the first of no link"
        );
        let second = slot4_link(&world, league, SECOND).expect("the second's");
        assert_eq!(second.playoff, playoff(&world));
        let first_block = &world.league_blocks()[0];
        assert_eq!(
            second.block.id, first_block.id,
            "its block the league's first"
        );
        let third = slot4_link(&world, league, THIRD).expect("the third's");
        assert_eq!(
            Some(third.playoff),
            first_block.playoffs,
            "the block's play-off"
        );
        let next = world.league_block(first_block.next.expect("a next block"));
        assert_eq!(third.block.id, next.id, "its block the next");
        assert!(
            slot4_link(&world, league, FOURTH).is_none(),
            "the next block of no play-off"
        );
        assert!(
            slot4_link(&world, league, FOURTH + 1).is_none(),
            "past them"
        );
        let world = self::world(LINKS, false);
        assert!(
            (0..=FOURTH).all(|division| slot4_link(&world, england(&world), division).is_none()),
            "a league the world plays none of"
        );
    }

    /// `f` on a play-offs' world of `world`'s English league.
    pub(crate) fn with_world<T>(
        world: &World,
        f: impl FnOnce(&mut PlayOffsWorld<'_, '_, NoFiles, fn(u8) -> Option<u8>>) -> T,
    ) -> T {
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let weights = [0; crate::career::selection::WEIGHTS];
        let selection = SelectionWorld {
            cup_weights: &weights,
            tournament_weights: &weights,
            second_file: no_second as fn(u8) -> Option<u8>,
        };
        let schedules = Schedules::default();
        let schedule = |_: u8| None;
        let mut split = SplitState::default();
        let mut host = Quiet;
        let mut hooks = NoComponents;
        let mut play = RecordPlay {
            reader: &reader,
            selection: &selection,
            schedules: &schedules,
            schedule: &schedule,
            splits: &[],
            phases: NO_PHASES,
            split: &mut split,
            host: &mut host,
            hooks: &mut hooks,
        };
        let none = |_: &RunningCompetition| false;
        let mut play_offs = PlayOffsWorld {
            world,
            league: england(world),
            pitch: Pitch::Seasonal,
            play: &mut play,
            friendly: &none,
        };
        f(&mut play_offs)
    }

    /// No country's second team file.
    fn no_second(_: u8) -> Option<u8> {
        None
    }

    /// `rebuild_play_offs` of `state` in `world`'s English league.
    fn rebuilt(world: &World, state: &mut CareerState) -> Result<(), PlayOffsError> {
        with_world(world, |play_offs| {
            let mut results = HomeWins(Squads {
                selected: Vec::new(),
                career: None,
            });
            let mut show = |_: &mut RunningCompetition, _| {};
            rebuild_play_offs(
                state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                play_offs,
                (&mut results, Running::default(), Game::Career),
                &mut show,
                &mut Rng::default(),
            )
        })
    }

    #[test]
    fn a_play_off_s_cup_round_is_recorded_in_the_calendar() {
        use crate::career::calendar::{KEY_CACHE_LEN, build, list};
        use crate::competition::cup::play_tests::{ONE_LEG, started};
        use openswos_team_resource::TeamControls;
        let world = world(LINKS, true);
        let mut state = career();
        state.teams.selected = (0..8)
            .map(|ordinal: u8| {
                let mut record = [0; RECORD_LEN];
                record[1] = ordinal;
                record[CONTROLS_AT] = if ordinal == 1 {
                    TeamControls::PlayerCoach as u8
                } else {
                    TeamControls::Computer as u8
                };
                record
            })
            .collect();
        state.scalars.num_selected_teams_inner = 8;
        state.scalars.team_selection_key_cache = vec![0; KEY_CACHE_LEN];
        let mut cup = started(8, [ONE_LEG; 6]);
        cup.set_comp_slot(PLAY_OFFS);
        let mut buffer = SlotBuffer::from_image(&[0; SLOT_LEN]);
        buffer.store(&cup, &TournamentState::default());
        build(&mut state, &buffer, (Game::Career, &[])).expect("the calendar");
        let held = Held::new(&state, false);
        let mut stage = TournamentState::default();
        stage.set_current_round_index(1);
        let mut later = state.clone();
        with_world(&world, |play_offs| {
            progress(
                &mut state,
                (&mut cup.clone(), &stage),
                CUP,
                (&mut *play_offs.play, &held, play_offs.friendly),
            )
            .expect("recorded");
            progress(
                &mut later,
                (&mut cup.clone(), &TournamentState::default()),
                CUP,
                (&mut *play_offs.play, &held, play_offs.friendly),
            )
            .expect("recorded");
        });
        let first = list(&state, 0).expect("the first round's entry");
        assert_eq!(state.scalars.team_selection_key_cache[first + TOTAL_AT], 1);
        assert_eq!(
            state.scalars.team_selection_key_cache,
            later.scalars.team_selection_key_cache
        );
    }

    #[test]
    fn a_division_of_no_play_off_rebuilds_nothing() {
        let world = world(LINKS, true);
        let mut state = career();
        state.scalars.current_division_index = 0;
        let before = state.clone();
        assert_eq!(rebuilt(&world, &mut state), Ok(()));
        assert_eq!(state, before);
    }

    #[test]
    fn a_play_off_of_no_slot_or_past_its_link_is_refused() {
        let world = world(LINKS, true);
        let mut state = career();
        state.scalars.current_division_index = SECOND;
        assert_eq!(
            rebuilt(&world, &mut state),
            Err(PlayOffsError::Slot(SlotError::Len(0)))
        );
        let mut cup = RunningCompetition::default();
        cup.set_competition_type(CUP);
        cup.set_num_teams(PAST_BLOCK);
        let mut buffer = SlotBuffer::from_image(&[0; SLOT_LEN]);
        buffer.store(&cup, &TournamentState::default());
        CareerSlot::Diy.store(&mut state, &buffer);
        assert!(
            matches!(rebuilt(&world, &mut state), Err(PlayOffsError::Link(_))),
            "a team past the block's readable records"
        );
    }
}
