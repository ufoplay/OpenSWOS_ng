//! The career's season's start (docs/PLAN.md M7 #9a; upstream src/career_status.c
//! `Career_SetCurrentCompetitionSlot`): a competition set into one of the career's slots, its
//! teams selected (or the selection's, or the club's in the play-offs' slot), started from its
//! record, stored, its days in the calendar and its matches to come recorded there.

use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use thiserror::Error;

use super::calendar::{CalendarError, build, retire};
use super::from_record::{FromRecord, Held, RecordPlay, RecordStart};
use super::match_stats::Game;
use super::play_offs::progress;
use super::pool::{self, PoolError};
use super::retired_rows::HeldNames;
use super::round_names::RoundNames;
use super::selection::{Selecting, SelectionError, Spec, select_teams};
use super::slots::{CareerSlot, SlotError};
use super::state::{CareerState, CareerStateError};
use super::state_hooks::{StateHooks, StateHost};
use super::team_file::TeamFiles;
use openswos_competition::cup::{StartError as CupStartError, start_cup};
use openswos_competition::league::{StartError as LeagueStartError, start_division};
use openswos_competition::national_cups::padded;
use openswos_competition::running::RunningCompetition;
use openswos_competition::tournament::{
    StartError as TournamentStartError, TournamentState, start_tournament,
};

/// Upstream's halt of a record of a type its slot takes not (`'DY'`).
const WRONG_SLOT: u16 = 0x4459;

/// A competition set into a slot: the slot, its record (its start, its teams' spec, its id) and
/// its record's names, its division, whether its teams are the selection's already, whether a
/// world's state championship (`COMPID_stateContest`, a tournament the league cup's slot takes).
#[derive(Debug, Clone, Copy)]
pub struct SlotStart<'a> {
    /// The slot.
    pub slot: CareerSlot,
    /// Its record.
    pub record: &'a FromRecord<'a>,
    /// Its record's names (`comp_name_table`'s): none for a record of the default names.
    pub names: Option<&'a HeldNames>,
    /// Its division.
    pub division: u16,
    /// Whether its teams are the selection's (`hasSelectedTeams`).
    pub selected: bool,
    /// Whether a world's state championship.
    pub state_contest: bool,
}

/// Why a competition cannot be set into a slot as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SeasonStartError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A slot of the career's.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// The competition's teams' selection.
    #[error(transparent)]
    Selection(#[from] SelectionError),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// A cup's start.
    #[error(transparent)]
    CupStart(#[from] CupStartError),
    /// A division's start.
    #[error(transparent)]
    DivisionStart(#[from] LeagueStartError),
    /// A tournament's start.
    #[error(transparent)]
    TournamentStart(#[from] TournamentStartError),
    /// The calendar.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The club's record.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// What the records' starts play with: the records' play, the contests' own rounds' names (the
/// calendar's).
pub struct StartPlay<'a, 'p, F, S> {
    /// The records' play.
    pub play: &'a mut RecordPlay<'p, F, S>,
    /// The contests' own rounds' names.
    pub round_names: RoundNames<'a>,
}

/// The type of `record`'s competition.
fn kind_of(record: &FromRecord<'_>) -> CompetitionType {
    match record.start {
        RecordStart::Division(_) => CompetitionType::League,
        RecordStart::Cup(_) => CompetitionType::Cup,
        RecordStart::Tournament(_) => CompetitionType::Tournament,
    }
}

/// Whether slot `slot` takes a record of type `kind` (upstream's checks): the league's any but a
/// cup; the play-offs' a cup; the European cups' any; the cups' a cup, a national coach's a
/// league or a tournament too, the league cup's a world's state championship too.
fn takes(slot: CareerSlot, kind: CompetitionType, (national, state_contest): (bool, bool)) -> bool {
    match slot {
        CareerSlot::Primary => kind != CompetitionType::Cup,
        CareerSlot::Diy => kind == CompetitionType::Cup,
        CareerSlot::EuroCups => true,
        CareerSlot::Secondary | CareerSlot::Tertiary => {
            (national && (kind == CompetitionType::League || kind == CompetitionType::Tournament))
                || (kind == CompetitionType::Tournament
                    && slot == CareerSlot::Tertiary
                    && state_contest)
                || kind == CompetitionType::Cup
        }
    }
}

/// Slot `slot`'s entries so far retired ([`retire`]) for the contest of competition id
/// `comp_id`, of type word `kind`, named `names`, a world's part is to set into it.
///
/// Faithful to the original: a world's part writes each of its contests over its one record,
/// which the slot still holds from its earlier one, before it retires the slot's entries. The
/// rows of a contest of the same id and type so keep the names of the one that follows it (a
/// closing season's play-offs' rows those of the opening one's).
///
/// # Errors
///
/// [`SeasonStartError::Slot`] for a slot not of a slot's bytes, [`SeasonStartError::Calendar`]
/// for a walk past the calendar's bytes.
pub(crate) fn retire_earlier(
    state: &mut CareerState,
    slot: CareerSlot,
    (comp_id, kind): (u8, CompetitionType),
    names: &HeldNames,
) -> Result<(), SeasonStartError> {
    let earlier = slot.buffer(state)?.competition();
    let at = usize::from(slot.index());
    if (earlier.comp_id(), earlier.kind()) == (comp_id, Some(kind))
        && let Some(Some(held)) = state.world.session.slot_names.get_mut(at)
    {
        names.clone_into(held);
    }
    retire(state, slot.index())?;
    Ok(())
}

/// A competition set into a career's slot (`Career_SetCurrentCompetitionSlot`): the slot holds
/// its record's names (its held pointer: [`SlotNames`]), the slot's word its index, the slot
/// loaded; a record of a type the slot takes not halts (0x4459). The
/// play-offs' slot's cup's teams the career club; else its teams the selection's (their
/// numbers into its teams' list), or selected by its spec ([`select_teams`], appended to the
/// selection) with the career pool's players on them ([`pool::apply_all`]). Started from its
/// record; its slot's word the slot's in the competition and the tournament's state; the slot's
/// type word the record's, the slot stored ([`CareerSlot::store`]), its days in the calendar
/// ([`build`]); but the play-offs', its matches to come recorded (`progress`). The career's
/// teams are held as outside an automatic advance (upstream's
/// `_careerAutoAdvanceInProgress` clear at a season's start).
///
/// [`SlotNames`]: super::retired_rows::SlotNames
///
/// # Errors
///
/// [`SeasonStartError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn set_slot<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    start: &SlotStart<'_>,
    (play, game): (&mut StartPlay<'_, '_, F, S>, Game),
    rng: &mut Rng,
) -> Result<(), SeasonStartError> {
    let slot = start.slot;
    let index = u16::from(slot.index());
    let mut buffer = slot.buffer(state)?;
    if let Some(held) = state
        .world
        .session
        .slot_names
        .get_mut(usize::from(slot.index()))
    {
        *held = start.names.cloned();
    }
    buffer.set_slot_word(index);
    buffer.load(competition, tournament);
    let kind = kind_of(start.record);
    let national = state.scalars.is_national_selector != 0;
    if !takes(slot, kind, (national, start.state_contest)) {
        return Err(SeasonStartError::Halt(WRONG_SLOT));
    }
    if slot == CareerSlot::Diy {
        let RecordStart::Cup(cup) = start.record.start else {
            return Err(SeasonStartError::Halt(WRONG_SLOT));
        };
        let club = [state.club[0], state.club[1]];
        let teams = usize::try_from(cup.record.teams).unwrap_or(0);
        for place in 0..teams {
            competition.set_cup_team(place, club);
        }
    } else if start.selected {
        let counted = usize::from(state.scalars.num_selected_teams_inner);
        for (place, record) in state.teams.selected.iter().take(counted).enumerate() {
            let number = [record[0], record[1]];
            match kind {
                CompetitionType::League => competition.set_league_team(place, number),
                CompetitionType::Cup => competition.set_cup_team(place, number),
                CompetitionType::Tournament => tournament.set_team(place, number),
            }
        }
    } else {
        let selecting = Selecting {
            game,
            loaded: state.scalars.career_loaded_flag != 0,
            auto_advance: false,
        };
        let numbers = select_teams(
            state,
            (play.play.reader, play.play.selection),
            start.record.spec,
            selecting,
            rng,
        )?;
        for (place, &team) in numbers.iter().enumerate() {
            let bytes = team.to_be_bytes();
            match kind {
                CompetitionType::League => competition.set_league_team(place, bytes),
                CompetitionType::Cup => competition.set_cup_team(place, bytes),
                CompetitionType::Tournament => tournament.set_team(place, bytes),
            }
        }
        if let Spec::WorldCup { cup, .. } = start.record.spec {
            padded(competition, cup);
        }
        pool::apply_all(state, game)?;
    }
    let held = Held::new(state, false, play.play.phases);
    let loader = |bytes| held.loaded(bytes);
    match start.record.start {
        RecordStart::Cup(cup) => {
            let copy_id = tournament.comp_id();
            start_cup(
                competition,
                cup,
                loader,
                &mut StateHooks::new(&mut *play.play.hooks, state, copy_id),
                rng,
            )?;
        }
        RecordStart::Tournament(record) => start_tournament(
            tournament,
            competition,
            record,
            (loader, &held),
            &mut StateHost::new(&mut *play.play.host, state),
            rng,
        )?,
        RecordStart::Division(division) => start_division(
            competition,
            division,
            play.play.schedules,
            play.play.splits,
            loader,
            rng,
        )?,
    }
    // Upstream's starts set the global phase as the competition's (`_viewRandomPhase`,
    // `DIY_ResetCompetitionProgressAndShuffle`, `DIY_InitCupBracketState`).
    state.scalars.view_random_phase = competition.view_random_phase();
    let [low, high] = index.to_le_bytes();
    tournament.set_comp_slot(low);
    tournament.set_slot_id(high);
    competition.set_comp_slot(low);
    competition.set_slot_id(high);
    buffer.set_kind(kind);
    buffer.store(competition, tournament);
    slot.store(state, &buffer);
    build(state, &buffer, (game, play.round_names))?;
    if slot == CareerSlot::Diy {
        return Ok(());
    }
    // Upstream loads the slot again here; the competition and the tournament's state are the
    // slot's already (the calendar reads the slot alone).
    let held = Held::new(state, false, play.play.phases);
    progress(
        state,
        (competition, &*tournament),
        Some(kind),
        (&mut *play.play, &held),
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_team_resource::TeamControls;
    use openswos_team_resource::layout::team_at;

    use super::*;
    use crate::auto_advance::tests::{NO_PHASES, Quiet};
    use crate::calendar::KEY_CACHE_LEN;
    use crate::params::CareerParams;
    use crate::roster::tests::{career, numbering};
    use crate::round_names::engine_names;
    use crate::selection::{SelectionWorld, WEIGHTS};
    use crate::team_file::TeamReader;
    use openswos_competition::cup::NoComponents;
    use openswos_competition::schedule::Schedules;
    use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
    use openswos_competition::start::Pitch;
    use openswos_competition::team_pool::TeamPools;
    use openswos_sim::RECORD_LEN;
    use openswos_world::WorldKnockout;
    use openswos_world::fixture::{national_cup, package};
    use openswos_world::{Source, World};

    /// The play-offs' slot's index.
    const PLAY_OFFS: u8 = 4;

    /// The cups' slot's index.
    const CUPS: u8 = 1;

    /// A world of no team file.
    pub(crate) struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// No country's second team file.
    fn no_second(_: u8) -> Option<u8> {
        None
    }

    /// `f` on the start's play of no team file, no schedule, no split, no component.
    pub(crate) fn with_play<T>(
        f: impl FnOnce(&mut StartPlay<'_, '_, NoFiles, fn(u8) -> Option<u8>>) -> T,
    ) -> T {
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let weights = [0; WEIGHTS];
        let selection = SelectionWorld {
            cup_weights: &weights,
            tournament_weights: &weights,
            second_file: no_second as fn(u8) -> Option<u8>,
        };
        let schedules = Schedules::default();
        let schedule = |_: &RunningCompetition| None;
        let mut host = Quiet;
        let mut hooks = NoComponents;
        let mut play = RecordPlay {
            reader: &reader,
            selection: &selection,
            schedules: &schedules,
            schedule: &schedule,
            splits: &[],
            phases: NO_PHASES,
            host: &mut host,
            hooks: &mut hooks,
            wages: &CareerParams::default(),
        };
        let mut start = StartPlay {
            play: &mut play,
            round_names: &engine_names,
        };
        f(&mut start)
    }

    /// The fixture world's second division's play-off, resolved from its record.
    fn play_off(world: &World) -> WorldKnockout {
        let competition = world
            .competition(&SymbolId("_div1Playoffs".to_owned()))
            .expect("the play-off");
        WorldKnockout::resolve(world, competition, Source::Record).expect("a knockout")
    }

    /// The career of empty slots and an empty calendar.
    pub(crate) fn empty_slots() -> CareerState {
        let mut state = career();
        for slot in [
            CareerSlot::Primary,
            CareerSlot::Secondary,
            CareerSlot::Tertiary,
            CareerSlot::EuroCups,
            CareerSlot::Diy,
        ] {
            slot.store(&mut state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
        }
        state.scalars.team_selection_key_cache = vec![0; KEY_CACHE_LEN];
        state
    }

    /// `record` set into `slot` of `state` (its teams the selection's: `selected`).
    fn set(
        state: &mut CareerState,
        slot: CareerSlot,
        record: &FromRecord<'_>,
        selected: bool,
    ) -> Result<RunningCompetition, SeasonStartError> {
        let mut competition = RunningCompetition::default();
        let mut tournament = TournamentState::default();
        with_play(|play| {
            set_slot(
                state,
                (&mut competition, &mut tournament),
                &SlotStart {
                    slot,
                    record,
                    names: None,
                    division: 0,
                    selected,
                    state_contest: false,
                },
                (play, Game::Career),
                &mut Rng::default(),
            )
        })?;
        Ok(competition)
    }

    #[test]
    fn each_slot_takes_its_records_types() {
        let plain = (false, false);
        let national = (true, false);
        let state_contest = (false, true);
        for kind in [CompetitionType::League, CompetitionType::Tournament] {
            assert!(takes(CareerSlot::Primary, kind, plain));
            assert!(!takes(CareerSlot::Diy, kind, national));
            assert!(!takes(CareerSlot::Secondary, kind, plain));
            assert!(takes(CareerSlot::Secondary, kind, national));
            assert!(takes(CareerSlot::Tertiary, kind, national));
        }
        assert!(!takes(CareerSlot::Primary, CompetitionType::Cup, national));
        assert!(takes(CareerSlot::Diy, CompetitionType::Cup, plain));
        for kind in [
            CompetitionType::League,
            CompetitionType::Cup,
            CompetitionType::Tournament,
        ] {
            assert!(takes(CareerSlot::EuroCups, kind, plain));
        }
        assert!(takes(CareerSlot::Secondary, CompetitionType::Cup, plain));
        assert!(takes(
            CareerSlot::Tertiary,
            CompetitionType::Tournament,
            state_contest
        ));
        assert!(
            !takes(
                CareerSlot::Secondary,
                CompetitionType::Tournament,
                state_contest
            ),
            "a state championship the league cup's slot's only"
        );
        assert!(!takes(
            CareerSlot::Tertiary,
            CompetitionType::League,
            state_contest
        ));
    }

    #[test]
    fn a_record_its_slot_takes_not_halts() {
        let world = World::from_package(&package()).expect("a valid world");
        let resolved = play_off(&world);
        let start = resolved.start(Pitch::Seasonal);
        let record = FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&[]),
            comp_id: start.record.comp_id,
        };
        let mut state = empty_slots();
        let before = state.clone();
        assert_eq!(
            set(&mut state, CareerSlot::Primary, &record, false),
            Err(SeasonStartError::Halt(WRONG_SLOT))
        );
        assert_eq!(state, before, "the career as it was");
        let mut state = career();
        assert_eq!(
            set(&mut state, CareerSlot::Diy, &record, false),
            Err(SeasonStartError::Slot(SlotError::Len(0))),
            "a slot of no image"
        );
    }

    #[test]
    fn a_slot_holds_its_record_s_names() {
        let world = World::from_package(&package()).expect("a valid world");
        let resolved = play_off(&world);
        let start = resolved.start(Pitch::Seasonal);
        let record = FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&[]),
            comp_id: start.record.comp_id,
        };
        let mut state = empty_slots();
        let names = HeldNames::of_pair("PLAY-OFF", "P.");
        with_play(|play| {
            set_slot(
                &mut state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                &SlotStart {
                    slot: CareerSlot::Diy,
                    record: &record,
                    names: Some(&names),
                    division: 0,
                    selected: false,
                    state_contest: false,
                },
                (play, Game::Career),
                &mut Rng::default(),
            )
        })
        .expect("the play-off set");
        let diy = usize::from(CareerSlot::Diy.index());
        assert_eq!(state.world.session.slot_names[diy], Some(names));
        set(&mut state, CareerSlot::Diy, &record, false).expect("set again");
        assert_eq!(
            state.world.session.slot_names[diy], None,
            "a record of the default names holds none"
        );
    }

    #[test]
    fn a_contest_of_the_record_the_slot_holds_renames_the_rows_before_it() {
        let world = World::from_package(&package()).expect("a valid world");
        let resolved = play_off(&world);
        let start = resolved.start(Pitch::Seasonal);
        let comp_id = start.record.comp_id;
        let record = FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&[]),
            comp_id,
        };
        let diy = usize::from(CareerSlot::Diy.index());
        let opening = HeldNames::of_pair("APERTURA", "AP.");
        let closing = HeldNames::of_pair("CLAUSURA", "CL.");
        let named = |contest: (u8, CompetitionType), held: Option<HeldNames>| {
            let mut state = empty_slots();
            set(&mut state, CareerSlot::Diy, &record, false).expect("set");
            state.world.session.slot_names[diy] = held;
            retire_earlier(&mut state, CareerSlot::Diy, contest, &closing).expect("retired");
            let rows = state.world.retired_rows.rows();
            rows.first().map(|row| row.long.clone())
        };
        assert_eq!(
            named((comp_id, CompetitionType::Cup), Some(opening.clone())),
            Some(b"CLAUSURA".to_vec()),
            "the same record's"
        );
        for other in [
            (comp_id + 1, CompetitionType::Cup),
            (comp_id, CompetitionType::Tournament),
        ] {
            assert_eq!(
                named(other, Some(opening.clone())),
                Some(b"APERTURA".to_vec()),
                "another record's"
            );
        }
        assert_eq!(
            named((comp_id, CompetitionType::Cup), None),
            None,
            "no contest held"
        );
    }

    #[test]
    fn the_play_offs_slot_s_cup_is_the_club_s_and_stored() {
        let world = World::from_package(&package()).expect("a valid world");
        let resolved = play_off(&world);
        let start = resolved.start(Pitch::Seasonal);
        let record = FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&[]),
            comp_id: start.record.comp_id,
        };
        let mut state = empty_slots();
        let competition =
            set(&mut state, CareerSlot::Diy, &record, false).expect("the play-off set");
        let stored = CareerSlot::Diy
            .buffer(&state)
            .expect("the slot")
            .competition();
        let teams = usize::try_from(start.record.teams).expect("teams");
        assert!(teams > 0, "a play-off of teams");
        let club = [state.club[0], state.club[1]];
        assert!(
            (0..teams).all(|place| stored.cup_team(place) == club),
            "its teams the club"
        );
        assert_eq!(stored.kind(), Some(CompetitionType::Cup));
        assert_eq!(stored.comp_slot(), PLAY_OFFS);
        assert_eq!(stored.slot_id(), 0);
        assert_eq!(
            state.scalars.view_random_phase,
            competition.view_random_phase(),
            "the career's phase the started cup's"
        );
        assert_ne!(
            state.scalars.team_selection_key_cache,
            vec![0; KEY_CACHE_LEN],
            "its days in the calendar"
        );
    }

    #[test]
    fn a_cup_of_the_selection_s_teams_takes_them_and_records_its_matches() {
        let world = World::from_package(&package()).expect("a valid world");
        let resolved = play_off(&world);
        let start = resolved.start(Pitch::Seasonal);
        let record = FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&[]),
            comp_id: start.record.comp_id,
        };
        let teams = u8::try_from(start.record.teams).expect("teams");
        let mut state = empty_slots();
        let country = state.club[0];
        state.teams.selected = (0..teams)
            .map(|ordinal| {
                let mut team = [0; RECORD_LEN];
                team[0] = country;
                team[1] = ordinal + teams;
                team[team_at::CONTROLS] = TeamControls::Computer as u8;
                team
            })
            .collect();
        state.scalars.num_selected_teams_inner = u16::from(teams);
        let mut earlier = SlotBuffer::from_image(&[0; SLOT_LEN]);
        earlier.set_kind(CompetitionType::Tournament);
        CareerSlot::Secondary.store(&mut state, &earlier);
        let unselected = state.clone();
        let competition =
            set(&mut state, CareerSlot::Secondary, &record, true).expect("the cup set");
        let stored = CareerSlot::Secondary
            .buffer(&state)
            .expect("the slot")
            .competition();
        let mut numbers: Vec<_> = (0..usize::from(teams))
            .map(|place| stored.cup_team(place))
            .collect();
        numbers.sort_unstable();
        let selected: Vec<_> = state
            .teams
            .selected
            .iter()
            .map(|team| [team[0], team[1]])
            .collect();
        assert_eq!(numbers, selected, "its teams the selection's");
        assert_eq!(
            stored.kind(),
            Some(CompetitionType::Cup),
            "the slot's type the cup's"
        );
        assert_eq!(
            state.teams.selected, unselected.teams.selected,
            "none selected"
        );
        assert_eq!(stored.comp_slot(), CUPS);
        assert_eq!(competition.comp_slot(), CUPS, "loaded again");
        assert_ne!(
            state.scalars.team_selection_key_cache, unselected.scalars.team_selection_key_cache,
            "its days in the calendar"
        );
    }

    #[test]
    fn a_world_s_cup_s_bracket_past_its_clubs_is_its_first_s() {
        let world = World::from_package(&package()).expect("a valid world");
        let resolved = play_off(&world);
        let start = resolved.start(Pitch::Seasonal);
        let teams = u8::try_from(start.record.teams).expect("teams");
        let mut state = empty_slots();
        let club = [state.club[0], state.club[1]];
        let clubs = [u16::from_be_bytes(club)];
        let cup = national_cup(1, teams);
        let listed = FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&clubs),
            comp_id: start.record.comp_id,
        };
        assert!(
            set(&mut state.clone(), CareerSlot::Secondary, &listed, false).is_err(),
            "a bracket of no teams past its listed one"
        );
        let record = FromRecord {
            spec: Spec::WorldCup {
                clubs: &clubs,
                cup: &cup,
            },
            ..listed
        };
        set(&mut state, CareerSlot::Secondary, &record, false).expect("the cup set");
        let stored = CareerSlot::Secondary
            .buffer(&state)
            .expect("the slot")
            .competition();
        assert!(
            (0..usize::from(teams)).all(|place| stored.cup_team(place) == club),
            "its places past its club its club"
        );
    }

    #[test]
    fn teams_selected_by_the_spec_take_the_pool_s_players() {
        let world = World::from_package(&package()).expect("a valid world");
        let resolved = play_off(&world);
        let start = resolved.start(Pitch::Seasonal);
        let record = FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&[]),
            comp_id: start.record.comp_id,
        };
        let mut state = empty_slots();
        // A pool counted past its records: upstream reads past them.
        state.scalars.num_foreign_market_players_2 = u16::MAX;
        assert!(matches!(
            set(&mut state.clone(), CareerSlot::Secondary, &record, false),
            Err(SeasonStartError::Pool(PoolError::Count(_)))
        ));
        assert!(
            !matches!(
                set(&mut state, CareerSlot::Secondary, &record, true),
                Err(SeasonStartError::Pool(_))
            ),
            "the selection's teams take none"
        );
    }
}
