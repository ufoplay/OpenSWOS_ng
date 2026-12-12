//! The menus a season's end shows of the career's own competitions, as their data needs them
//! (the menus themselves the view's): a league's table's (sorted first), a cup's, a tournament's
//! slot's (upstream src/diy_competition.c `DIY_EditCompetitionSlot`, a career's game: the stage
//! and the tournament's fields each way around the stage's menu).

use super::country::{Advancing, SeasonEndError};
use crate::career::auto_advance::Shown;
use crate::career::from_record::{CareerLoads, Held};
use crate::career::state::CareerState;
use crate::career::state_hooks::StateHooks;
use crate::career::team_file::TeamFiles;
use crate::competition::cup::next_round;
use crate::competition::league::{LeagueRules, sort_table};
use crate::competition::running::RunningCompetition;
use crate::competition::tournament::TournamentState;

/// The header's identity bytes a slot's menu copies from the tournament to its stage
/// (`DIY_EditCompetitionSlot`'s bytes 2 to 0x31, its name's pointer among them).
const IDENTITY: std::ops::RangeInclusive<usize> = 2..=0x31;

/// A stage's `hasGroups` before its menu; the last stage's.
const STAGE: i16 = 1;

/// See [`STAGE`].
const LAST_STAGE: i16 = 2;

/// A finished stage's flag's low byte (`competitionFinished`'s, as upstream writes a byte).
const FINISHED: u8 = 0xFF;

/// The league's table's menu shown, view only (`ShowDiyLeaguesTournamentMenu(1, 1, 0)`): its
/// table sorted first, as the menu sorts it.
pub(super) fn show_table<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
) -> Result<(), SeasonEndError> {
    sort(state, advancing)?;
    (advancing.show)(advancing.competition, Shown::League { view_only: true });
    Ok(())
}

/// The cup's menu shown, view only (`ShowDIYCupMenuWithParams(1, 1, 0)`).
pub(super) fn show_cup<F, S, R>(advancing: &mut Advancing<'_, '_, F, S, R>) {
    (advancing.show)(advancing.competition, Shown::Cup { view_only: true });
}

/// The league's table sorted (`DIY_SortLeagueTableByStandings`): its groups' round robin the
/// world's of their size, the teams' names the career's.
pub(super) fn sort<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
) -> Result<(), SeasonEndError> {
    let competition = &mut *advancing.competition;
    let size = u8::try_from(competition.total_matches_in_round()).ok();
    let schedule = size.and_then(|size| (advancing.play.schedule)(size));
    let rules = LeagueRules {
        schedule: schedule.as_ref(),
        splits: advancing.play.splits,
        phases: advancing.play.phases,
    };
    let held = Held::new(state, advancing.running.career, advancing.play.phases);
    sort_table(competition, &rules, &held)?;
    Ok(())
}

/// A tournament's slot's menu in a career (`DIY_EditCompetitionSlot(1, 1, 0)`, a career's
/// game): the stage's identity bytes the tournament's, the stage marked a stage (the last
/// stage, the last) and its states the tournament's; a knockout stage its iterator the
/// tournament's, its cup's menu shown, the tournament's iterator the stage's, its result, match
/// and states the stage's, its finished flag's byte the stage's finish's, the stage's next round
/// arranged once a round is played (`DIY_UpdateCompetitionProgress`); a stage of groups its
/// table's menu shown, its finished flag's byte its matches' end (`minSubstitutes` none).
pub(super) fn edit_slot<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
) -> Result<(), SeasonEndError> {
    let current = usize::from(advancing.tournament.round_complete().cast_unsigned());
    if !TournamentState::has_slot(current) {
        return Err(SeasonEndError::Past);
    }
    let knockout = advancing.tournament.slot_is_league_format(current) == 0;
    let tournament = &*advancing.tournament;
    let mut image = *advancing.competition.image();
    image[IDENTITY].copy_from_slice(&tournament.image()[IDENTITY]);
    let mut stage = RunningCompetition::from_image(&image);
    let last =
        current.wrapping_add(1) == usize::from(tournament.total_matches_in_round().cast_unsigned());
    stage.set_has_groups(if last { LAST_STAGE } else { STAGE });
    if knockout {
        stage.set_round_iterator(tournament.has_groups());
    }
    stage.set_slot_state_b(tournament.slot_state_b());
    stage.set_slot_state_a(tournament.slot_state_a());
    stage.set_slot_state_c(tournament.slot_state_c());
    *advancing.competition = stage;
    if knockout {
        show_cup(advancing);
    } else {
        show_table(state, advancing)?;
    }
    let stage = &*advancing.competition;
    let tournament = &mut *advancing.tournament;
    if knockout {
        tournament.set_has_groups(stage.round_iterator());
    }
    tournament.set_result_code(stage.result_code());
    tournament.set_match_started(stage.match_started());
    tournament.set_career_team_involved(stage.career_team_involved());
    tournament.set_slot_state_b(stage.slot_state_b());
    tournament.set_slot_state_a(stage.slot_state_a());
    tournament.set_slot_state_c(stage.slot_state_c());
    let finished = if knockout {
        stage.competition_finished() != 0
    } else {
        stage.min_substitutes() == 0
    };
    let [_, high] = tournament.competition_finished().to_le_bytes();
    tournament.set_competition_finished(i16::from_le_bytes([
        if finished { FINISHED } else { 0 },
        high,
    ]));
    if knockout && stage.round_complete() != 0 {
        let copy_id = tournament.comp_id();
        next_round(
            advancing.competition,
            &mut StateHooks::new(&mut *advancing.play.hooks, state, copy_id),
        )?;
    }
    Ok(())
}
