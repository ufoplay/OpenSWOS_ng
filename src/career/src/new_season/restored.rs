//! What a loaded career plays on with that its save leaves out (docs/PLAN.md §5.5): the
//! original keeps it outside what it saves, and a career loaded played on otherwise than the
//! same career played through. Each is worked out again from the competitions the save does
//! hold, after the original's own load ([`after_load`](super::loaded::after_load)): always, a
//! load changes no career.
//!
//! - The teams of a national coach's group's table: the save has its rows' lines alone, and the
//!   original takes each row's place for its team. The coach's own team was another's, and its
//!   matches another team's.
//! - The clubs of a world's league cup under way: without them its winner was not known, nor its
//!   European place.
//! - The round drawn of a world's state championship: without it the next round's draw was the
//!   game's own.
//! - The places of a world's play-off's round, and the stage's table it was made from: without
//!   it the play-off that follows it (the champions of both stages') was not played.
//! - The club's last tie of its continental cups once decided: the load looks for the next one
//!   and finds none. The season's record had no result of it, nor the trophies a final won.
//!
//! The points won between each two clubs before their league's split are in none of them: the
//! save keeps those in a member of our own (`split_head_to_head`).

use openswos_competition::codes::Activity;
use openswos_competition::league::identify_rows;
use openswos_competition::league_phase::PhaseContests;
use openswos_competition::running::{RunningCompetition, STANDINGS_ROWS, StandingsRow};
use openswos_competition::slot::HeldNames;
use openswos_competition::tournament::TournamentState;
use openswos_competition::world_playoff::{ContestKind, STAGES};
use openswos_competitions_json_resource::CompetitionType;
use openswos_world::World;

use super::loaded::{LoadError, Loaded, played_this_season};
use crate::conti_season::TIE_INDEX;
use crate::from_record::Held;
use crate::save::slots::stage_of_groups;
use crate::season_end::Quaternary;
use crate::slots::{CareerSlot, SlotError};
use crate::state::CareerState;
use crate::world_host::{club_of, state_contest};

/// What the save of the career `state` leaves out worked out again, its competitions in play
/// `loaded`: the league's slot's one loaded again into the competition under way and the
/// tournament's state when its table's teams are.
///
/// # Errors
///
/// [`LoadError`] for a slot of the state's not a slot's, or one whose teams are read past it.
pub fn restore(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    world: &World,
    loaded: &mut Loaded,
) -> Result<(), LoadError> {
    if restore_group_teams(state, world.league_phases())? {
        CareerSlot::Primary
            .buffer(state)?
            .load(competition, tournament);
    }
    let cups = [CareerSlot::Secondary, CareerSlot::Tertiary];
    for (slot, playing) in cups.into_iter().zip(loaded.cups) {
        if playing {
            let cup = slot.buffer(state)?.competition();
            state.world.cups.restore_listed(world.national_cups(), &cup);
        }
    }
    if loaded.cups[1] {
        restore_state_contest(state, world)?;
    }
    if state.world.play_off.kind == Some(ContestKind::Spec) {
        let round = CareerSlot::Diy.buffer(state)?.competition();
        let league = CareerSlot::Primary.buffer(state)?.competition();
        let parts = &mut state.world;
        parts.session.pairs = i32::from(round.match_pairs_per_round());
        let play_off = &parts.play_off;
        if usize::from(play_off.stage) < STAGES {
            parts.split.restore_stage_knockout(
                world.splits(),
                &league,
                (play_off.country, play_off.play_off),
            );
        }
    }
    if let Some(names) = decided_tie(state, world)? {
        let session = &mut state.world.session;
        session.slot_names[usize::from(CareerSlot::EuroCups.index())] = Some(names);
        session.quaternary = Some(Quaternary::Built);
        loaded.in_play.quaternary = session.quaternary;
    }
    Ok(())
}

/// The names of the club's tie of a world's continental cup the European cups' slot holds
/// decided, this season's, the tie made last again; none while it is played, nor for another
/// contest.
fn decided_tie(state: &mut CareerState, world: &World) -> Result<Option<HeldNames>, LoadError> {
    let Some(cups) = world.continental_cups() else {
        return Ok(None);
    };
    if state.scalars.euro_cup_slot_index != TIE_INDEX {
        return Ok(None);
    }
    let slot = CareerSlot::EuroCups.buffer(state)?;
    if slot.competition().activity() != Activity::Over || !played_this_season(state, &slot)? {
        return Ok(None);
    }
    let club = club_of(state);
    Ok(state
        .world
        .conti
        .restore_decided(cups, club)
        .map(|[long, short]| HeldNames::of_pair(&long, &short)))
}

/// The teams of the league's slot's table again, of a tournament's stage of groups: each row
/// the stage plays its team's, found by its number among the career's, the rows it does not
/// play none's (the selected teams' first, as before any). Whether they were: not for another
/// competition, nor for a stage with a team the career holds none of (its save's rows kept).
fn restore_group_teams(state: &mut CareerState, phases: &PhaseContests) -> Result<bool, SlotError> {
    let mut slot = CareerSlot::Primary.buffer(state)?;
    let tournament = slot.tournament();
    if slot.kind() != Some(CompetitionType::Tournament) || !stage_of_groups(&tournament) {
        return Ok(false);
    }
    let mut stage = slot.stage();
    for at in 0..STANDINGS_ROWS {
        let line = stage.row(at).line;
        stage.set_row(at, StandingsRow { team: 0, line });
    }
    let held = Held::new(state, false, phases);
    if identify_rows(&mut stage, &|team| held.loaded(team)).is_err() {
        return Ok(false);
    }
    slot.store(&stage, &tournament);
    CareerSlot::Primary.store(state, &slot);
    Ok(true)
}

/// The round drawn of the career club's state championship, in the league cup's slot, again;
/// nothing for another competition there.
fn restore_state_contest(state: &mut CareerState, world: &World) -> Result<(), SlotError> {
    let slot = CareerSlot::Tertiary.buffer(state)?;
    if let Some(contest) = state_contest(world, state) {
        let around = contest.world(slot.tournament().comp_id());
        contest.career.restore_lists(&around, &slot.stage());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_career_save_resource::SeasonInformation;
    use openswos_competition::conti::{EDITION_MARK, EditionResult, fixture::cups};
    use openswos_competition::running::IMAGE_LEN;
    use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
    use openswos_competition::table::Line;
    use openswos_competition::world_playoff::SEASON_END;
    use openswos_competitions_json_resource::SymbolId;
    use openswos_save_json_resource::SaveString;
    use openswos_world::fixture::package_of_cups;
    use openswos_world_rules_resource::{
        ContestDraw, ContestStage, DrawKind, LeagueSplit, LeagueSplits, PointsRule, Relegation,
        SimulatedClub, SplitGroup, SplitPair, SplitStage, State, StateChampionships, StateContest,
        StateCountry, StatePoolFile, StateSimulation,
    };

    use super::*;
    use crate::roster::tests::{CLUB, COUNTRY};
    use crate::season_start::tests::empty_slots;

    /// The selected team's number ([`career`](crate::roster::tests::career)'s).
    const SELECTED: u16 = 0x0A02;

    /// A team the career holds none of.
    const UNKNOWN: u16 = 0x0B05;

    /// The state championship's competition id.
    const STATE_CONTEST: u8 = 247;

    /// The play-off the league's stage ends with.
    const PLAY_OFF: u8 = 3;

    /// The state championship of the career club's country: one state's, its second stage a
    /// draw of four by pairs.
    fn state_country() -> StateCountry {
        StateCountry {
            country: COUNTRY,
            states_file: 0xC8,
            first_state: 100,
            states: vec![State {
                key: 1,
                contest: StateContest {
                    names: ["STATE".to_owned(), "ST.".to_owned()],
                    begin_month: 1,
                    end_month: 4,
                    win_points: 3,
                    meetings: 1,
                    stages: vec![ContestStage {
                        groups: 1,
                        clubs: 2,
                        qualifiers: 1,
                        round: 0,
                    }],
                    teams: vec![CLUB, SELECTED],
                    calendar: None,
                    draws: vec![ContestDraw {
                        byes: 0,
                        kind: DrawKind::Pairs,
                        size: 0,
                        host: false,
                        two_legs: false,
                        codes: vec![0, 1],
                    }],
                },
                simulation: StateSimulation {
                    groups: 1,
                    group_size: 2,
                    relegated: 0,
                    qualifiers: 0,
                    clubs: [CLUB, SELECTED]
                        .map(|word| SimulatedClub { word, strength: 1 })
                        .to_vec(),
                    matches: Vec::new(),
                    relegation: Relegation::Bottom,
                    knockouts: Vec::new(),
                },
            }],
            pool_files: vec![StatePoolFile {
                runs: true,
                file: 0xC8,
                map_at: 0,
                map_len: 0,
                spares: Vec::new(),
                pools: Vec::new(),
            }],
        }
    }

    /// A league of the career club's country of two clubs whose one stage keeps its table, the
    /// first, and ends with play-off [`PLAY_OFF`].
    fn split() -> LeagueSplit {
        LeagueSplit {
            country: COUNTRY,
            division: 0,
            clubs: 2,
            cycles: 1,
            days_before: 0,
            days: vec![vec![SplitPair {
                home: 0,
                away: 1,
                matrix: false,
            }]],
            weeks: None,
            stages: vec![SplitStage {
                first_day: 0,
                groups: vec![SplitGroup {
                    first: 0,
                    size: 2,
                    points: PointsRule::Kept,
                }],
                reset: false,
                keep: false,
                rows: false,
                wins: false,
                hosts: None,
                places: None,
                members: None,
                stage_title: Some(PLAY_OFF),
                table: Some(0),
                annual: false,
            }],
        }
    }

    /// The fixture's world: a league cup, a state championship, other confederations' cups, a
    /// split league.
    fn world() -> World {
        let mut package = package_of_cups();
        package.rules.state_championships = Some(StateChampionships {
            comp_id: STATE_CONTEST,
            template: SymbolId("_euroCup".to_owned()),
            countries: vec![state_country()],
        });
        package.rules.continental_cups = Some(cups());
        package.rules.league_splits = Some(LeagueSplits {
            splits: vec![split()],
        });
        World::from_package(&package).expect("a valid world")
    }

    /// What [`restore`] makes of `state`, its cups in play `cups`: what it found in play, the
    /// competition under way.
    fn restored(state: &mut CareerState, cups: [bool; 2]) -> (Loaded, RunningCompetition) {
        let mut loaded = Loaded {
            cups,
            ..Loaded::default()
        };
        let mut competition = RunningCompetition::default();
        restore(
            state,
            (&mut competition, &mut TournamentState::default()),
            &world(),
            &mut loaded,
        )
        .expect("restored");
        (loaded, competition)
    }

    /// `competition` stored in `slot`, a cup's of `teams` teams in the grid's order.
    fn cup_of(state: &mut CareerState, slot: CareerSlot, comp_id: u8, teams: &[u16]) {
        let mut view = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        view.set_kind(CompetitionType::Cup);
        view.set_activity(Activity::InPlay);
        view.set_comp_id(comp_id);
        view.set_num_teams(i16::try_from(teams.len()).expect("few"));
        for (place, team) in teams.iter().enumerate() {
            view.set_cup_team(place, team.to_be_bytes());
            view.set_grid_pairing(place, u8::try_from(place).expect("few"));
        }
        put(state, slot, &view);
    }

    /// `view` as `slot`'s first bytes, the rest zero.
    fn put(state: &mut CareerState, slot: CareerSlot, view: &RunningCompetition) {
        let mut image = [0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(view.image());
        slot.store(state, &SlotBuffer::from_image(&image));
    }

    /// A tournament's stage of groups of `teams` in the league's slot, every row's team the
    /// first's as the save leaves them.
    fn groups_of(state: &mut CareerState, teams: &[u16]) {
        let mut tournament = SlotBuffer::from_image(&[0; SLOT_LEN]).tournament();
        tournament.set_kind(CompetitionType::Tournament);
        tournament.set_slot_is_league_format(0, 1);
        let mut stage = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        stage.set_kind(CompetitionType::League);
        stage.set_num_teams(i16::try_from(teams.len()).expect("few"));
        for (row, team) in teams.iter().enumerate() {
            stage.set_league_team(row, team.to_be_bytes());
            stage.set_shuffle_and_pad(row, u8::try_from(row).expect("few"));
        }
        for row in 0..STANDINGS_ROWS {
            let line = Line {
                points: u16::try_from(row).expect("few"),
                ..Line::default()
            };
            stage.set_row(row, StandingsRow { team: 7, line });
        }
        let mut slot = SlotBuffer::from_image(&[0; SLOT_LEN]);
        slot.set_kind(CompetitionType::Tournament);
        slot.store(&stage, &tournament);
        CareerSlot::Primary.store(state, &slot);
    }

    /// The teams of the first three rows of `stage`, each row's line its own.
    fn rows(stage: &RunningCompetition) -> [i32; 3] {
        std::array::from_fn(|at| {
            let row = stage.row(at);
            assert_eq!(usize::from(row.line.points), at, "the line kept");
            row.team
        })
    }

    #[test]
    fn a_group_s_table_s_rows_take_their_teams_again() {
        let mut state = empty_slots();
        groups_of(&mut state, &[CLUB, SELECTED]);
        let (_, competition) = restored(&mut state, [false; 2]);
        let saved = CareerSlot::Primary.buffer(&state).expect("a slot");
        for stage in [&saved.stage(), &competition] {
            assert_eq!(
                rows(stage),
                [-1, 0, 0],
                "the club's, the selected one's, none"
            );
        }
    }

    #[test]
    fn a_group_of_a_team_not_held_and_a_league_keep_their_rows() {
        let mut state = empty_slots();
        groups_of(&mut state, &[CLUB, UNKNOWN]);
        let before = state.clone();
        let (_, competition) = restored(&mut state, [false; 2]);
        assert_eq!(state, before);
        assert_eq!(competition, RunningCompetition::default(), "not loaded");
        let mut league = empty_slots();
        let before = league.clone();
        restored(&mut league, [false; 2]);
        assert_eq!(league, before);
    }

    #[test]
    fn a_world_s_cup_under_way_lists_its_clubs_again() {
        let world = world();
        let comp_id = world.national_cups()[0].comp_id;
        let mut state = empty_slots();
        cup_of(&mut state, CareerSlot::Tertiary, comp_id, &[SELECTED, CLUB]);
        let fresh = state.world.cups.clone();
        restored(&mut state, [true, false]);
        assert_eq!(state.world.cups, fresh, "the club does not play it");
        let mut expected = fresh.clone();
        let cup = CareerSlot::Tertiary
            .buffer(&state)
            .expect("a slot")
            .competition();
        expected.restore_listed(world.national_cups(), &cup);
        restored(&mut state, [false, true]);
        assert_eq!(state.world.cups, expected);
        assert_ne!(expected, fresh, "its clubs");
    }

    #[test]
    fn a_state_championship_s_round_is_drawn_again() {
        let mut state = empty_slots();
        state.world.states.played = Some(0);
        let mut tournament = SlotBuffer::from_image(&[0; SLOT_LEN]).tournament();
        tournament.set_comp_id(STATE_CONTEST);
        let mut stage = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        stage.set_kind(CompetitionType::Cup);
        stage.set_num_teams(2);
        stage.set_grid_pairing(0, 1);
        stage.set_grid_pairing(1, 0);
        let mut slot = SlotBuffer::from_image(&[0; SLOT_LEN]);
        slot.set_kind(CompetitionType::Tournament);
        tournament.set_kind(CompetitionType::Tournament);
        slot.store(&stage, &tournament);
        CareerSlot::Tertiary.store(&mut state, &slot);
        let before = state.world.states.clone();
        restored(&mut state, [true, false]);
        assert_eq!(state.world.states, before, "not in the league cup's slot");
        restored(&mut state, [false, true]);
        assert_eq!(state.world.states.lists.round[..2], [1, 0]);
    }

    #[test]
    fn a_play_off_s_places_and_its_stage_s_table_are_again_there() {
        let mut state = empty_slots();
        let mut round = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        round.set_match_pairs_per_round(4);
        put(&mut state, CareerSlot::Diy, &round);
        let parts = &mut state.world;
        let bank = parts.split.stages.bank_mut(0);
        (bank.used, bank.key, bank.counts[0]) = (1, COUNTRY, 2);
        bank.tables[0][1].team = SELECTED;
        (parts.play_off.country, parts.play_off.play_off) = (COUNTRY, PLAY_OFF);
        let unmade = state.clone();
        restored(&mut state, [false; 2]);
        assert_eq!(state, unmade, "no play-off");
        for (stage, table) in [(0, Some(vec![0, SELECTED])), (SEASON_END, None)] {
            let mut state = unmade.clone();
            (state.world.play_off.kind, state.world.play_off.stage) =
                (Some(ContestKind::Spec), stage);
            restored(&mut state, [false; 2]);
            assert_eq!(state.world.session.pairs, 4);
            let knockout = state.world.split.stage_knockout.clone();
            assert!(knockout.iter().all(|made| !made.due), "built already");
            let teams = knockout.map(|made| made.table.iter().map(|row| row.team).collect());
            assert_eq!(teams, table, "stage {stage}");
        }
    }

    /// A career whose club's tie of cup B (the fixture's second) is decided in the European
    /// cups' slot, the season's row's cup named.
    fn decided_career() -> CareerState {
        let mut state = empty_slots();
        cup_of(&mut state, CareerSlot::EuroCups, 0, &[SELECTED, CLUB]);
        let mut view = CareerSlot::EuroCups
            .buffer(&state)
            .expect("a slot")
            .competition();
        view.set_activity(Activity::Over);
        put(&mut state, CareerSlot::EuroCups, &view);
        state.scalars.euro_cup_slot_index = TIE_INDEX;
        state.seasons = vec![SeasonInformation {
            cup_3: SaveString(b"B".to_vec()),
            ..SeasonInformation::default()
        }]
        .into();
        let edition = &mut state.world.conti.conti.edition;
        edition.mark = EDITION_MARK;
        edition.manager = CLUB.swap_bytes();
        edition.results_count = 1;
        edition.results[0] = EditionResult {
            cup: 1,
            round: 1,
            value: 0,
        };
        state
    }

    /// The names the European cups' slot of `state` holds.
    fn cup_names(state: &CareerState) -> Option<HeldNames> {
        state.world.session.slot_names[usize::from(CareerSlot::EuroCups.index())].clone()
    }

    #[test]
    fn a_continental_tie_decided_is_again_the_slot_s() {
        let mut state = decided_career();
        let (loaded, _) = restored(&mut state, [false; 2]);
        assert_eq!(cup_names(&state), Some(HeldNames::of_pair("B", "B")));
        assert_eq!(loaded.in_play.quaternary, Some(Quaternary::Built));
        assert_eq!(state.world.session.quaternary, Some(Quaternary::Built));
    }

    #[test]
    fn a_tie_played_or_last_season_s_or_another_contest_is_none() {
        /// A change that leaves no tie decided.
        type Change = fn(&mut CareerState);
        let others: [Change; 4] = [
            |state| {
                let mut view = CareerSlot::EuroCups
                    .buffer(state)
                    .expect("a slot")
                    .competition();
                view.set_activity(Activity::InPlay);
                put(state, CareerSlot::EuroCups, &view);
            },
            |state| state.seasons = vec![SeasonInformation::default()].into(),
            |state| state.scalars.euro_cup_slot_index = 0,
            |state| state.world.conti.conti.edition.results_count = 0,
        ];
        for (at, change) in others.into_iter().enumerate() {
            let mut state = decided_career();
            change(&mut state);
            let before = state.clone();
            let (loaded, _) = restored(&mut state, [false; 2]);
            assert_eq!(state, before, "change {at}");
            assert_eq!(loaded.in_play.quaternary, None);
        }
        let mut plain = decided_career();
        let world = World::from_package(&package_of_cups()).expect("a valid world");
        assert_eq!(decided_tie(&mut plain, &world), Ok(None), "no such cups");
    }
}
