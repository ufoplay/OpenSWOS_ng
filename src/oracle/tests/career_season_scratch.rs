//! `openswos_core::career::season_scratch` against upstream's src/diy_competition.c
//! `DIY_UpdatePromotionRelegationScratchCounts`, `DIY_ApplyPromotionRelegationWeightsToScratch`,
//! `DIY_ValidateLeagueScratchBuffer`, `DIY_CopyCompetitionTeamIndexTable`,
//! `DIY_LoadLeagueScratchFromTable` and `DIY_SaveLeagueScratchToTable`: a random competition
//! under way (a league's table of the career's teams, the club among them now and then; a cup's
//! grid, ties and teams, each held mostly), a random scratch (its moves in pairs that balance,
//! now and then one that does not, around the loaded file's numbers), a team file loaded or none
//! (now and then its country's over two files), a play-off's random weights: the competition, the
//! scratch, the indices gathered and the career after alike, each halt alike. Cases ours refuses
//! (a place, an entry, a team or a count past upstream's tables: upstream reads past them) are
//! left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::season_scratch::{
    GLOBAL_TEAM_NUMBERS, Scratch, ScratchError, gather_qualified,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, TeamFile, Teams};
use openswos_core::competition::cup::CupPlayError;
use openswos_core::competition::league::PlayError;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_oracle::{Oracle, tables};
use openswos_world_rules_resource::SecondFile;
use proptest::prelude::*;

/// The teams' file, the teams' ordinals (more than the selected hold).
const FILE: u8 = 0x0E;

/// See [`FILE`].
const ORDINALS: u8 = 12;

/// A file of [`FILE`]'s country (in a case's world, its second).
const SECOND: u8 = 0xC4;

/// A standings row's bytes.
const ROW_BYTES: u16 = 18;

/// The calls: the moves counted, the weights applied, the checks, the indices gathered, the
/// scratch loaded, saved.
const CALLS: u8 = 6;

/// The most teams a case's competition has.
const TEAMS: u8 = 10;

/// A play-off's weights: as many as its places' rows reach (a grid's index a signed byte).
const WEIGHTS: usize = 256;

/// The global numbers a case's moves and records lie around [`FILE`]'s first one: before it,
/// past it.
const BEFORE: u16 = 12;

/// See [`BEFORE`].
const PAST: u16 = 100;

/// No team (`0xFFFF`).
const NONE: u16 = u16::MAX;

/// A team's number of [`FILE`].
fn team() -> impl Strategy<Value = u16> {
    (0..ORDINALS).prop_map(|ordinal| u16::from_be_bytes([FILE, ordinal]))
}

/// [`FILE`]'s first global number in the world.
fn base() -> u16 {
    squad_names::WORLD
        .team_numbering()
        .base(TeamFileNumber(FILE))
}

/// A global number around [`FILE`]'s first.
fn global() -> impl Strategy<Value = u16> {
    let base = base();
    (0..BEFORE + PAST).prop_map(move |at| (base + at).saturating_sub(BEFORE))
}

/// A team's identity in the table: a selected team's place mostly, the club's, a negative one.
fn identity() -> impl Strategy<Value = i32> {
    prop_oneof![
        8 => 0..i32::from(ORDINALS),
        2 => Just(-1),
        1 => any::<i32>(),
    ]
}

/// A competition's image: random, its league's, cup's and gathering's fields of a few teams.
fn competition() -> impl Strategy<Value = [u8; IMAGE_LEN]> {
    (
        (
            prop::collection::vec(any::<u8>(), IMAGE_LEN),
            prop::bool::weighted(0.8),
            1..=i16::from(TEAMS),
            (0..4i16, 0..4i16),
            prop_oneof![8 => (0..5i16, 0..5i16), 1 => (any::<i16>(), any::<i16>())],
        ),
        (
            prop::collection::vec((0..16u16, prop::bool::weighted(0.03)), 16),
            prop::collection::vec(identity(), 16),
        ),
        (
            1..5i16,
            prop::collection::vec(0..TEAMS, 10),
            prop::collection::vec(any::<u8>(), 8),
            prop::collection::vec(team(), 16),
        ),
    )
        .prop_map(
            |(
                (bytes, league, teams, (promoted, relegated), (finished, rounds)),
                (order, identities),
                (pairs, grid, results, cup),
            )| {
                let image: [u8; IMAGE_LEN] = bytes.try_into().expect("an image");
                let mut competition = RunningCompetition::from_image(&image);
                if league {
                    competition.set_competition_type(0);
                }
                competition.set_num_teams(teams);
                competition.set_round_complete(promoted);
                competition.set_current_round_index(relegated);
                competition.set_competition_finished(finished);
                competition.set_num_rounds(rounds);
                for (place, &(row, odd)) in order.iter().enumerate() {
                    competition.set_team_entry_offset(place, row * ROW_BYTES + u16::from(odd));
                }
                for (row, &identity) in identities.iter().enumerate() {
                    let mut standing = competition.row(row);
                    standing.team = identity;
                    competition.set_row(row, standing);
                }
                competition.set_match_pairs_per_round(pairs);
                for (place, &index) in grid.iter().enumerate() {
                    competition.set_grid_pairing(place, index);
                }
                for (tie, &result) in results.iter().enumerate() {
                    competition.set_cup_round_result(tie, result);
                }
                for (index, &team) in cup.iter().enumerate() {
                    competition.set_cup_team(index, team.to_be_bytes());
                }
                *competition.image()
            },
        )
}

/// A scratch of moves around [`FILE`]'s numbers: pairs that balance, now and then one that does
/// not.
fn scratch() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec((global(), global(), any::<u8>()), 0..6),
        prop::option::weighted(0.15, (0..GLOBAL_TEAM_NUMBERS, 1..=u8::MAX)),
    )
        .prop_map(|(pairs, odd)| {
            let mut moves = vec![0u8; GLOBAL_TEAM_NUMBERS];
            for (up, down, by) in pairs {
                let up = &mut moves[usize::from(up)];
                *up = up.wrapping_add(by);
                let down = &mut moves[usize::from(down)];
                *down = down.wrapping_sub(by);
            }
            if let Some((at, by)) = odd {
                moves[at] = moves[at].wrapping_add(by);
            }
            moves
        })
}

/// A record of team `number`, its global number `global`.
fn record(bytes: Vec<u8>, number: [u8; 2], global: u16) -> [u8; RECORD_LEN] {
    let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
    record[..2].copy_from_slice(&number);
    record[2..4].copy_from_slice(&global.to_le_bytes());
    record
}

/// Whether ours refuses for a reason upstream reads past its tables for.
fn legitimate(error: ScratchError) -> bool {
    matches!(
        error,
        ScratchError::League(PlayError::PlacePastOrder(_) | PlayError::EntryNotRow(_))
            | ScratchError::Cup(CupPlayError::TiesPastGrid(_))
            | ScratchError::NoTeam(_)
            | ScratchError::PastScratch(_)
            | ScratchError::Weights
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_scratch_is_kept_as_upstream_keeps_it(
        image in competition(),
        (selected, club) in (
            prop::collection::vec(
                (prop::collection::vec(any::<u8>(), RECORD_LEN), prop::bool::weighted(0.92), global()),
                usize::from(ORDINALS),
            ),
            prop::option::weighted(0.2, team()),
        ),
        (club_global, table, moves, weights) in (
            global(),
            prop::collection::vec(any::<u8>(), GLOBAL_TEAM_NUMBERS),
            scratch(),
            prop::collection::vec(prop_oneof![6 => Just(0u8), 2 => Just(1), 2 => Just(u8::MAX), 1 => any::<u8>()], WEIGHTS),
        ),
        (file, second) in (
            prop::option::weighted(0.7, (
                prop::bool::weighted(0.7),
                prop::collection::vec((prop::collection::vec(any::<u8>(), RECORD_LEN), global()), 0..6),
            )),
            prop::bool::weighted(0.3),
        ),
        call in 0..CALLS,
    ) {
        let mut numbering = squad_names::WORLD.team_numbering().clone();
        let bases: Vec<u16> = (0..=u8::MAX).map(|file| numbering.base(TeamFileNumber(file))).collect();
        // (Before the lock: the table's read takes it.)
        prop_assert_eq!(tables::team_file_bases().expect("built"), bases, "upstream's bases");
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let second_files = if second {
            numbering.second_files.push(SecondFile { country: TeamFileNumber(FILE), file: TeamFileNumber(SECOND) });
            vec![(FILE, SECOND)]
        } else {
            Vec::new()
        };
        // Each team held mostly, in order.
        let selected: Vec<[u8; RECORD_LEN]> = selected
            .into_iter()
            .zip(0..ORDINALS)
            .filter(|((_, held, _), _)| *held)
            .map(|((bytes, _, global), ordinal)| record(bytes, [FILE, ordinal], global))
            .collect();
        let scalars = CareerScalars {
            sel_team_number: club.unwrap_or(NONE),
            current_team_number: NONE,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            current_match_players: (0..32).collect(),
            diy_league_season_state_table: table,
            ..CareerScalars::default()
        };
        let mut club_record = [0x5A; CAREER_RECORD_LEN];
        if let Some(club) = club {
            club_record[..2].copy_from_slice(&club.to_be_bytes());
        }
        club_record[2..4].copy_from_slice(&club_global.to_le_bytes());
        let file = file.map(|(own, records)| {
            let number = if own { FILE } else { SECOND };
            let records = records
                .into_iter()
                .zip(0..)
                .map(|((bytes, global), ordinal)| record(bytes, [number, ordinal], global))
                .collect();
            TeamFile { number, records }
        });
        let drawn = CareerState {
            scalars,
            club: Box::new(club_record),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { selected: selected.into(), file, ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let mut state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut scratch = Scratch { moves: moves.clone() };
        let mut ours = RunningCompetition::from_image(&image);
        let mut gathered = Vec::new();
        let outcome = match call {
            0 => scratch.count_moves(&mut state, &ours),
            1 => scratch.apply_weights(&mut state, (&mut ours, &weights), false),
            2 => scratch.validate(&state, &numbering),
            3 => gather_qualified(&ours, &mut gathered),
            4 => {
                scratch = Scratch::load(&state);
                Ok(())
            }
            _ => {
                scratch.save(&mut state);
                Ok(())
            }
        };
        let mut theirs = || oracle.scratch_call(call, &image, (&moves, &weights, &second_files));
        match outcome {
            Ok(()) => {
                let theirs = theirs();
                prop_assert!(theirs.is_ok(), "upstream halts: {:?}", theirs.as_ref().err());
                let (competition, after, indices) = theirs.expect("called");
                prop_assert_eq!(ours.image(), &*competition, "the competition after");
                prop_assert_eq!(scratch.moves, after, "the scratch after");
                prop_assert_eq!(gathered, indices, "the indices gathered");
                prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, state, "the career after");
            }
            Err(ScratchError::Halt(reason)) => prop_assert_eq!(theirs().err(), Some(reason), "upstream's halt"),
            Err(ScratchError::NotHeld(_)) => prop_assert!(theirs().is_err(), "upstream halts"),
            Err(error) => prop_assert!(legitimate(error), "refused: {}", error),
        }
    }
}
