//! `openswos_core::career::play_offs::rebuild_play_offs` against upstream's src/diy_competition.c
//! `DIY_RebuildCompetitionAndTeamSelectionCaches`: England's second, third and fourth divisions
//! of a synthetic team file (their clubs England's real teams renumbered), the club one of the
//! division's (the player's), the division played to its end in the league's slot (its qualified teams its
//! table's), its play-off's cup started in the play-offs' slot (its teams the division's first,
//! its slot the fifth) and in the calendar; the season shown a career's. The play-off's teams
//! its link's qualified teams, its round to come in the calendar: the competition, the
//! tournament's state, the menus, the career and both generators after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use openswos_career_save_resource::SeasonInformation;
use openswos_common::TeamFileNumber;
use openswos_core::career::auto_advance::{Running, Shown};
use openswos_core::career::calendar::build;
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::match_stats::Game;
use openswos_core::career::play_offs::{PlayOffsWorld, rebuild_play_offs, slot4_link};
use openswos_core::career::round_names::engine_names;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::{CareerState, Contests};
use openswos_core::competition::cup::{NoComponents, WorldKnockout, start_cup};
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::{LoadedTeam, Pitch};
use openswos_core::competition::tournament::TournamentState;
use openswos_core::sim::{MatchTeam, RECORD_LEN};
use openswos_core::world::{CompetitionRef, LeagueRef, Source};
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_team_resource::TeamControls;
use season_harness::{
    FileClubs, ORDINAL_OFFSET, Ours, SEASONAL, Setting, WORLD, compare, competitions, files_of,
    no_adjust, play_prepared, prepare_division,
};

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// England's team file.
const ENGLAND: u8 = 8;

/// England's divisions with a play-off of their own.
const DIVISIONS: [u16; 3] = [1, 2, 3];

/// The cases of each division.
const CASES: usize = 11;

/// The play-offs' slot's byte (`_careerCompetitionSlotPtrTable[4]`).
const PLAY_OFFS_SLOT: u8 = 4;

/// The club's place among its division's clubs, by the case.
const CLUB_PLACES: [u8; CASES] = [0, 1, 2, 3, 4, 5, 6, 7, 9, 13, 17];

/// An offer accepted (none to come: the job offers' parts stop at their gate).
const ACCEPTED: u16 = 0;

/// A team record's controls' offset (`teamControls`).
const CONTROLS_AT: usize = 4;

/// England's league.
fn league() -> LeagueRef {
    let (league, _) = competitions(&WORLD, TeamFileNumber(ENGLAND));
    let CompetitionRef::League(league) = league else {
        panic!("a league");
    };
    league
}

/// The club of a case in `division`: its place among the division's clubs.
fn club_of(division: u16, place: u8) -> u16 {
    let files = files_of(&WORLD, TeamFileNumber(ENGLAND));
    let Some(FileClubs::Divisions(counts)) = files.get(&ENGLAND) else {
        panic!("England's divisions");
    };
    let before: u8 = counts.iter().take(usize::from(division)).sum();
    u16::from_be_bytes([ENGLAND, ORDINAL_OFFSET + before + place])
}

/// The selected team of number `bytes` as a competition loads it.
fn loaded(state: &CareerState, bytes: [u8; 2]) -> Option<LoadedTeam> {
    let counted = usize::from(state.scalars.num_selected_teams_inner);
    let (index, record) = state
        .teams
        .selected
        .iter()
        .take(counted)
        .enumerate()
        .find(|(_, record)| record[..2] == bytes)?;
    let team = MatchTeam::selected(record);
    Some(LoadedTeam {
        identity: i32::try_from(index).ok()?,
        controls: TeamControls::try_from(record[CONTROLS_AT]).ok()?,
        prices: std::array::from_fn(|slot| team.price(slot).cast_unsigned()),
    })
}

/// The career of `division` prepared on ours: the season shown, the records upstream holds, no
/// offer to come, the division played to its end in the league's slot (its selection in play),
/// its play-off's cup started in the play-offs' slot and in the calendar.
fn prepare(ours: &mut Ours<'_, '_>, index: usize, division: u16) {
    let showing = u16::try_from(index).expect("a season");
    ours.simulation.session.day.season = showing;
    ours.preparation.session.day.season = showing;
    ours.state.seasons = vec![SeasonInformation::default(); ROWS];
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL];
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    let scalars = &mut ours.state.scalars;
    scalars.current_season_showing = showing;
    scalars.current_division_index = division;
    scalars.team_no_offer_accepted = ACCEPTED;
    // The club the player's, as a career's is.
    ours.state.club[CONTROLS_AT] = TeamControls::PlayerCoach as u8;
    let [division_byte, _] = division.to_le_bytes();
    prepare_division(
        ours,
        (CompetitionRef::League(league()), ENGLAND, division_byte),
    );
    ours.state
        .restore_selected()
        .expect("the league's selection");
    let link = slot4_link(&WORLD, league(), division).expect("the division's play-off");
    let resolved = WorldKnockout::resolve(
        &WORLD,
        CompetitionRef::Playoff(link.playoff),
        Source::Record,
    )
    .expect("the play-off");
    let start = resolved.start(Pitch::Seasonal);
    let mut cup = RunningCompetition::default();
    for place in 0..usize::from(start.record.teams.cast_unsigned()) {
        let record = ours.state.teams.selected[place];
        cup.set_cup_team(place, [record[0], record[1]]);
    }
    let state = &ours.state;
    start_cup(
        &mut cup,
        &start,
        |bytes| loaded(state, bytes),
        &mut NoComponents,
        &mut Rng::default(),
    )
    .expect("the play-off started");
    cup.set_comp_slot(PLAY_OFFS_SLOT);
    let mut buffer = SlotBuffer::from_image(&[0; SLOT_LEN]);
    buffer.store(&cup, &TournamentState::default());
    CareerSlot::Diy.store(&mut ours.state, &buffer);
    build(&mut ours.state, &buffer, (Game::Career, &engine_names)).expect("the calendar");
}

/// The play-offs' slot's cup's teams.
fn cup_teams(state: &CareerState) -> Vec<[u8; 2]> {
    let cup = CareerSlot::Diy
        .buffer(state)
        .expect("the slot")
        .competition();
    (0..usize::from(cup.num_teams().cast_unsigned()))
        .map(|place| cup.cup_team(place))
        .collect()
}

/// Upstream's first generator as ours starts (the harness sets the second).
fn reset_primary(oracle: &mut Oracle) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = Generator::default();
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
}

#[test]
fn the_play_offs_caches_rebuild_as_upstream_s() {
    let mut oracle = Oracle::lock();
    for (case, &division) in DIVISIONS.iter().enumerate() {
        for (at, &place) in CLUB_PLACES.iter().enumerate() {
            let index = case * CASES + at;
            let setting = Setting {
                files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
                index,
                club: club_of(division, place),
                contests: Contests::default(),
                adjust: no_adjust,
            };
            reset_primary(&mut oracle);
            let (outcome, played) = play_prepared(
                &mut oracle,
                &setting,
                |ours| prepare(ours, index, division),
                |ours| {
                    let shown = &mut ours.shown;
                    let mut show = |_: &mut RunningCompetition, menu: Shown| shown.push(menu);
                    let none = |_: &RunningCompetition| false;
                    let mut world = PlayOffsWorld {
                        world: &WORLD,
                        league: league(),
                        pitch: Pitch::Seasonal,
                        play: &mut *ours.play,
                        friendly: &none,
                    };
                    let before = cup_teams(&ours.state);
                    rebuild_play_offs(
                        &mut ours.state,
                        (&mut ours.competition, &mut ours.tournament),
                        &mut world,
                        (&mut *ours.simulation, Running::default(), Game::Career),
                        &mut show,
                        &mut ours.rng,
                    )
                    .map(|()| before)
                },
            );
            let id = format!("division {division}, case {index}");
            let before = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
            assert_ne!(
                cup_teams(&played.state),
                before,
                "{id}: the play-off's teams set"
            );
            assert_eq!(
                played.state.scalars.competition_slot_updated_flag, 1,
                "{id}"
            );
            let advanced = oracle
                .career_play_offs(((false, false, false, false), SEASONAL), division)
                .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
            let primary = played.rng.primary;
            compare(&mut oracle, &id, played, advanced);
            assert_eq!(
                oracle.rand_state(),
                RandState {
                    seed: primary.seed,
                    xor_index: primary.xor_index,
                    xor_key: primary.xor_key,
                },
                "{id}: the first generator"
            );
        }
    }
}
