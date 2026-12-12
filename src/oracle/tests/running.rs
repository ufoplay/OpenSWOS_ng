//! `openswos_core::competition::running` against upstream's `DIYCompetitionEx`
//! (include/game_types.h): any image, every field the port reads is the field the C reads,
//! both views of each union included, so every offset is the compiler's. Without upstream's
//! checkout the oracle is not built and these tests are not either (`tests/available.rs`
//! says so).
#![cfg(not(oracle_unavailable))]

#[macro_use]
mod header;

use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition, STANDINGS_ROWS};
use openswos_oracle::Oracle;
use proptest::collection::vec;
use proptest::prelude::*;

/// The places of the league's order (`teamEntryOffsets[64]`).
/// The rows a league phase's state follows (`LEAGUE_PHASE_CLUBS`).
const PHASE_ROWS: usize = 36;

const PLACES: usize = 64;

/// The league's team slots (`leagueTeamIds[14]`).
const LEAGUE_TEAMS: usize = 14;

/// A cup's rounds (`roundLegs[6]` and its two siblings).
const CUP_ROUNDS: usize = 6;

/// A cup's round results (`cupRoundResults[100]`).
const CUP_RESULTS: usize = 100;

/// The cup's aggregates (`cupAggregateScores[48]`).
const AGGREGATES: usize = 48;

/// The divisions' qualifiers (`qualifiedTeamsByDivision[8]`).
const DIVISIONS: usize = 8;

/// The phases' months (`phaseStartMonths[128]`).
const PHASES: usize = 128;

/// The shuffle order's bytes (`teamShuffleOrder[698]`).
const SHUFFLE: usize = 698;

/// The month progression's bytes (`progTable[12]`).
const PROG: usize = 12;

/// The bracket scratch's tail (`scratchTail[0x184]`).
const TAIL: usize = 388;

/// A split league's rows (`LEAGUE_SPLIT_MAX_CLUBS`): its state's arrays.
const SPLIT_ROWS: usize = 32;

/// The port's team bytes as the native word the C reads.
fn word(team: [u8; 2]) -> u16 {
    u16::from_ne_bytes(team)
}

proptest! {
    #[test]
    fn every_field_is_where_upstream_s_compiler_puts_it(bytes in vec(any::<u8>(), IMAGE_LEN)) {
        let image: [u8; IMAGE_LEN] = bytes.try_into().expect("the image's bytes");
        let c = Oracle::lock().competition_fields(&image);
        let ours = RunningCompetition::from_image(&image);
        prop_assert_eq!(ours.image(), &image);
        // The header.
        assert_header!(ours, c.header);
        prop_assert_eq!((ours.min_substitutes(), ours.points_for_win()), (c.min_substitutes, c.points_for_win));
        // The match data, both views.
        prop_assert_eq!(
            [
                ours.league_min_substitutes(),
                ours.league_max_substitutes(),
                ours.has_groups_diy(),
                ours.total_matches_per_section(),
                ours.total_matches_per_section_live(),
            ],
            c.league_words
        );
        for place in 0..PLACES {
            prop_assert_eq!(ours.team_entry_offset(place), c.team_entry_offsets[place]);
            prop_assert_eq!(ours.shuffle_and_pad(place), c.shuffle_and_pad[place]);
        }
        prop_assert_eq!((0..LEAGUE_TEAMS).map(|team| word(ours.league_team(team))).collect::<Vec<_>>(), c.league_team_ids);
        prop_assert_eq!((ours.competition_format(), ours.round_format()), (c.competition_format, c.round_format));
        prop_assert_eq!(ours.cup_current_match_index(), c.cup_current_match_index);
        for round in 0..CUP_ROUNDS {
            prop_assert_eq!(
                [ours.cup_round_legs(round), ours.cup_round_extra_time(round), ours.cup_round_penalties(round)],
                [c.cup_round_rules[0][round], c.cup_round_rules[1][round], c.cup_round_rules[2][round]]
            );
        }
        prop_assert_eq!((0..CUP_RESULTS).map(|result| ours.cup_round_result(result)).collect::<Vec<_>>(), c.cup_round_results);
        // The rest.
        prop_assert_eq!((0..AGGREGATES).map(|score| ours.cup_aggregate_score(score)).collect::<Vec<_>>(), c.cup_aggregate_scores);
        prop_assert_eq!((0..DIVISIONS).map(|division| ours.qualified_team_by_division(division)).collect::<Vec<_>>(), c.qualified_teams_by_division);
        prop_assert_eq!(
            [ours.matches_played_count(), ours.league_current_slot(), ours.league_match_progress(), ours.league_total_matches()],
            c.league_counters
        );
        prop_assert_eq!(
            [ours.half_group_count(), ours.matches_per_half(), ours.half_groups_counter(), ours.section_matches_progress()],
            c.section_words
        );
        prop_assert_eq!((0..PHASES).map(|phase| ours.phase_start_month(phase)).collect::<Vec<_>>(), c.phase_start_months);
        for team in 0..PLACES {
            prop_assert_eq!(word(ours.cup_team(team)), c.cup_team_ids[team]);
            prop_assert_eq!(ours.grid_pairing(team), c.team_grid_pairings[team]);
            prop_assert_eq!(ours.team_offset(team), c.team_offset_table[team]);
        }
        prop_assert_eq!((0..SHUFFLE).map(|place| ours.shuffle_order(place)).collect::<Vec<_>>(), c.team_shuffle_order);
        prop_assert_eq!(
            [ours.second_leg_counter(), ours.group_section_flag(), ours.match_count(), ours.total_matches(), ours.cur_month_idx()],
            c.scratch_words
        );
        prop_assert_eq!((0..PROG).map(|byte| ours.prog_table(byte)).collect::<Vec<_>>(), c.prog_table);
        prop_assert_eq!((0..TAIL).map(|byte| ours.scratch_tail(byte)).collect::<Vec<_>>(), c.scratch_tail);
        let split = &c.league_split;
        prop_assert_eq!(ours.split_magic(), split.magic);
        prop_assert_eq!(
            [ours.split_entry(), ours.split_frozen(), ours.split_clubs(), ours.split_comp_id()],
            split.bytes
        );
        for row in 0..SPLIT_ROWS {
            prop_assert_eq!(
                (ours.split_place_row(row), ours.split_group(row), ours.split_pre(row)),
                (split.place_row[row], split.group[row], split.pre[row])
            );
        }
        let phase = &c.league_phase;
        for (index, &[home, away]) in phase.calendar.iter().enumerate() {
            prop_assert_eq!(
                (ours.phase_calendar(2 * index), ours.phase_calendar(2 * index + 1)),
                (home, away)
            );
        }
        for row in 0..PHASE_ROWS {
            prop_assert_eq!(
                (ours.phase_away_goals(row), ours.phase_away_wins(row), ours.phase_discipline(row)),
                (phase.away_goals[row], phase.away_wins[row], phase.discipline[row])
            );
        }
        for (index, &(team, words)) in c.standings.iter().enumerate().take(STANDINGS_ROWS) {
            let row = ours.row(index);
            let line = row.line;
            prop_assert_eq!(row.team, team);
            prop_assert_eq!(
                [line.played, line.won, line.drawn, line.lost, line.goals_for, line.goals_against, line.points],
                words
            );
        }
    }
}
