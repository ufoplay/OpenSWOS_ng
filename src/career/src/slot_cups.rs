//! A world's simulated cups' builds written into the career's slots (docs/PLAN.md M8 #6e4b;
//! upstream src/world_cupd.c `build_tie`, `build_cup64`; src/world_supercup.c and src/ic2026.c
//! `build`): the career club's tie into the play-offs' slot, the level cup's rest from its round
//! of 64 into the league cup's slot, each a [`SlotBuild`] of
//! [`SlotCups`](openswos_competition::slot_cups::SlotCups)' day.
//!
//! The play-offs' slot then holds no play-off of the league's: upstream clears its link
//! (`_diyCompetitionTablePtr`), so the league's end rebuilds none
//! ([`rebuild_play_offs`](super::play_offs::rebuild_play_offs)); the session's holders say so.

use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use openswos_save_json_resource::SaveString;
use thiserror::Error;

use super::auto_advance::Running;
use super::calendar::CalendarError;
use super::from_record::{FromRecord, RecordStart};
use super::match_stats::Game;
use super::play_offs::{PlayOffsError, fill_play_offs};
use super::retired_rows::HeldNames;
use super::season_start::{SeasonStartError, SlotStart, StartPlay, retire_earlier, set_slot};
use super::selection::Spec;
use super::slots::{CareerSlot, SlotError};
use super::state::{CareerState, CareerStateError};
use super::team_file::TeamFiles;
use openswos_competition::cup::RecordError;
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot_cup::SlotCup;
use openswos_competition::slot_cups::SlotBuild;
use openswos_competition::start::Pitch;
use openswos_competition::tournament::TournamentState;
use openswos_world::World;
use openswos_world::WorldKnockout;

/// Why a slot's cup cannot be written into its slot as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SlotCupError {
    /// The cup's record over the world's header play-off.
    #[error(transparent)]
    Record(#[from] RecordError),
    /// The calendar.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The record set into its slot.
    #[error(transparent)]
    Start(#[from] SeasonStartError),
    /// The play-offs' slot's teams.
    #[error(transparent)]
    PlayOffs(#[from] PlayOffsError),
    /// A slot of the career's.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// The season's row.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// `build` written into its slot in `world`, on the session's `pitch`, played with `play`
/// (`running`: the career's teams held as in an automatic advance, a career's `game`).
///
/// The play-offs' slot's tie (`build_tie`): the slot's earlier contest's entries retired, its
/// record set into the slot ([`set_slot`]: its cup's places the career club), then its clubs
/// selected into it and its round to come in the calendar (`fill_play_offs`, the slot's menu
/// states the league's). The league cup's slot's rest of the cup (`build_cup64`): the slot's
/// entries retired, its record set into the slot (its clubs selected by its list), its menu
/// states the league's, the slots marked updated, the season's row's league cup its name.
///
/// # Errors
///
/// [`SlotCupError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn write_slot_cup<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (world, pitch): (&World, Pitch),
    (play, running, game): (&mut StartPlay<'_, '_, F, S>, Running, Game),
    build: &SlotBuild,
    rng: &mut Rng,
) -> Result<(), SlotCupError> {
    let (slot, cup) = match build {
        SlotBuild::PlayOffs(cup) => (CareerSlot::Diy, cup),
        SlotBuild::LeagueCup(cup) => (CareerSlot::Tertiary, cup),
    };
    let resolved = WorldKnockout::slot_cup(world, cup)?;
    let start = resolved.start(pitch);
    let [long, short] = &cup.names;
    let names = HeldNames::of_pair(long, short);
    retire_earlier(state, slot, (cup.comp_id, CompetitionType::Cup), &names)?;
    set_slot(
        state,
        (&mut *competition, &mut *tournament),
        &SlotStart {
            slot,
            record: &FromRecord {
                start: RecordStart::Cup(&start),
                spec: Spec::Listed(&cup.teams),
                comp_id: cup.comp_id,
            },
            names: Some(&names),
            division: 0,
            selected: false,
            state_contest: false,
        },
        (&mut *play, game),
        rng,
    )?;
    match build {
        SlotBuild::PlayOffs(_) => {
            let buffer = CareerSlot::Diy.buffer(state)?;
            fill_play_offs(
                state,
                (competition, tournament),
                (buffer, &cup.teams),
                &mut *play.play,
                (running, game),
                rng,
                |_, _| {},
            )?;
        }
        SlotBuild::LeagueCup(_) => league_cup_written(state, cup)?,
    }
    Ok(())
}

/// The league cup's slot after its record is set (`build_cup64`): its menu states the
/// league's, the slots marked updated, the season's row's league cup `cup`'s name (upstream's
/// `strPtr2` at the slot's `namePtr`).
fn league_cup_written(state: &mut CareerState, cup: &SlotCup) -> Result<(), SlotCupError> {
    let league = CareerSlot::Primary.buffer(state)?.tournament();
    let mut buffer = CareerSlot::Tertiary.buffer(state)?;
    buffer.set_slot_states([
        league.slot_state_a(),
        league.slot_state_b(),
        league.slot_state_c(),
    ]);
    CareerSlot::Tertiary.store(state, &buffer);
    state.scalars.competition_slot_updated_flag = 1;
    let [name, _] = &cup.names;
    state.current_season_mut()?.cup_2 = SaveString(name.as_bytes().to_vec());
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_career_save_resource::SeasonInformation;

    use super::*;
    use crate::play_offs::tests::{LINKS, with_world};
    use crate::roster::tests::career;
    use crate::round_names::engine_names;
    use crate::season_end::tests::world;
    use openswos_competition::slot::{SLOT_LEN, SlotBuffer};

    /// A tie of the play-offs' slot.
    fn tie() -> SlotCup {
        SlotCup {
            comp_id: 201,
            team_number: -1,
            weeks: [60, 60],
            round_rules: vec![0x04],
            names: ["SERIE D CUP".to_owned(), "SD CUP".to_owned()],
            teams: vec![0x0800, 0x0801],
            continental: false,
        }
    }

    #[test]
    fn a_world_naming_no_header_play_off_writes_nothing() {
        let world = world(LINKS, true);
        let mut state = career();
        let before = state.clone();
        let written = with_world(&world, |play_offs| {
            let mut play = StartPlay {
                play: &mut *play_offs.play,
                round_names: &engine_names,
            };
            write_slot_cup(
                &mut state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                (&world, Pitch::Seasonal),
                (&mut play, Running::default(), Game::Career),
                &SlotBuild::PlayOffs(tie()),
                &mut Rng::default(),
            )
        });
        assert_eq!(
            written,
            Err(SlotCupError::Record(RecordError::NoSlotHeader))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn the_league_cup_s_rest_takes_the_league_s_menu_states_and_names_the_season_s_cup() {
        let mut state = career();
        state.seasons = vec![SeasonInformation::default(); 2].into();
        state.scalars.current_season_showing = 1;
        let mut league = SlotBuffer::from_image(&[0; SLOT_LEN]);
        league.set_slot_states([3, -2, 7]);
        CareerSlot::Primary.store(&mut state, &league);
        CareerSlot::Tertiary.store(&mut state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
        league_cup_written(&mut state, &tie()).expect("written");
        let states = CareerSlot::Tertiary
            .buffer(&state)
            .expect("the slot")
            .tournament();
        assert_eq!(
            [
                states.slot_state_a(),
                states.slot_state_b(),
                states.slot_state_c()
            ],
            [3, -2, 7]
        );
        assert_eq!(state.scalars.competition_slot_updated_flag, 1);
        assert_eq!(state.seasons[1].cup_2, SaveString(b"SERIE D CUP".to_vec()));
        assert_eq!(state.seasons[0].cup_2, SaveString::default());
    }
}
