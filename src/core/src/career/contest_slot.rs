//! The career club's contest written into the career's slot 4 (docs/PLAN.md M8 #6i8; upstream
//! src/world_playoff.c `put_in_slot4`, `k_slot4`): built at the league's end
//! ([`PlayoffState::career_league_ended`](crate::competition::world_playoff::PlayoffState::career_league_ended))
//! or at the calendar's advance ([`PlayoffState::advance`]), its record
//! ([`PlayoffState::record`]) set into the slot as a world's cup's tie is
//! ([`write_slot_cup`](super::slot_cups::write_slot_cup)), its first round laid out once the
//! slot is loaded.
//!
//! The play-offs' slot then holds no play-off of the league's: upstream clears its link
//! (`_diyCompetitionTablePtr`), so the league's end rebuilds none; the session's holders say so
//! (the slot's holder another contest).

use openswos_rng::Rng;

use super::auto_advance::Running;
use super::calendar::retire;
use super::from_record::{FromRecord, RecordStart};
use super::match_stats::Game;
use super::play_offs::fill_play_offs;
use super::season_start::{SlotStart, StartPlay, set_slot};
use super::selection::Spec;
use super::slot_cups::SlotCupError;
use super::slots::CareerSlot;
use super::state::CareerState;
use super::team_file::TeamFiles;
use crate::competition::cup::WorldKnockout;
use crate::competition::running::RunningCompetition;
use crate::competition::start::Pitch;
use crate::competition::tournament::TournamentState;
use crate::competition::world_playoff::{ContestRecord, PlayOff, PlayoffState};
use crate::world::World;

/// The career club's contest `contest`, of record `record` (its state's, [`PlayoffState::record`])
/// and play-off `play_off`, written into slot 4 in `world`, on the session's `pitch`, played
/// with `play` (`running`: the career's teams held as in an automatic advance, a career's
/// `game`): the slot's earlier contest's entries retired, the record set into the slot
/// ([`set_slot`]: its cup's places the career club), then its clubs selected into it, the slot
/// loaded and the contest's first round laid out ([`PlayoffState::first_round`], its places into
/// `pairs`: `s_pairs`), its round to come in the calendar ([`fill_play_offs`], the slot's menu
/// states the league's).
///
/// # Errors
///
/// [`SlotCupError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn write_contest<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (world, pitch): (&World, Pitch),
    (play, running, game): (&mut StartPlay<'_, '_, F, S>, Running, Game),
    (contest, record, play_off, pairs): (&mut PlayoffState, &ContestRecord, &PlayOff<'_>, &mut i32),
    rng: &mut Rng,
) -> Result<(), SlotCupError> {
    let resolved = WorldKnockout::contest(world, record);
    let start = resolved.start(pitch);
    retire(state, CareerSlot::Diy.index())?;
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
        (&mut *play.play, play.friendly),
        (running, game),
        rng,
        |competition| contest.first_round(competition, play_off, pairs),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::play_offs::tests::{LINKS, with_world};
    use crate::career::roster::tests::career;
    use crate::career::season_end::tests::world;
    use crate::career::season_start::SeasonStartError;
    use crate::career::slots::SlotError;
    use crate::competition::cup::CupRecord;
    use crate::competition::world_playoff::ContestKind;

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
        let before = state.clone();
        let mut contest = PlayoffState {
            kind: Some(ContestKind::UpperPlayOut),
            count: 2,
            ..PlayoffState::default()
        };
        let mut pairs = 0;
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
                cups: &[],
                friendly: play_offs.friendly,
            };
            write_contest(
                &mut state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                (&world, Pitch::Seasonal),
                (&mut play, Running::default(), Game::Career),
                (&mut contest, &record(), &play_off, &mut pairs),
                &mut Rng::default(),
            )
        });
        assert_eq!(
            written,
            Err(SlotCupError::Start(SeasonStartError::Slot(SlotError::Len(
                0
            ))))
        );
        assert_eq!(state, before);
        assert_eq!(contest.ties, 0, "no first round laid out");
    }
}
