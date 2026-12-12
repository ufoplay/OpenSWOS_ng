//! The SWOS 96/97 Mod's rules a world plays, in a career (docs/PLAN.md M8 #6b; upstream
//! src/world_rules.c `WorldRules_CpuDay`): each calendar day, the computer's selected clubs'
//! injuries and suspensions counted down once ([`computer_clubs_day`], a world's calendar
//! component's); the keepers' injuries' generator kept with the career
//! ([`WorldParts::keepers`](super::state::WorldParts::keepers)).
//!
//! Copyright (c) 2026 Davide Lorigliola. MIT licence (the SWOS 96/97 Mod 4.1's cpucards.py, as
//! upstream's world_rules.c ports it).

use openswos_rng::Rng;

use super::selection::SELECTED_TEAMS;
use super::state::CareerState;
use openswos_sim::{MatchTeam, ModRules, RECORD_LEN, SimError, StatusRules, computer_day};

/// A calendar day's countdowns of the career's selected clubs the computer plays (upstream
/// `WorldRules_CpuDay`): with either of `rules`' statuses kept, each counted down once by
/// `status` (its cards by the last played match's mode, `_plgD3Param`), drawn by `rng`; the
/// selected teams counted, at most [`SELECTED_TEAMS`].
///
/// # Errors
///
/// [`SimError`] when a club's line-up names no record of it; the clubs before it are counted
/// down.
pub(crate) fn computer_clubs_day(
    state: &mut CareerState,
    (rules, status): (&ModRules, &StatusRules),
    rng: &mut Rng,
) -> Result<(), SimError> {
    if !rules.computer_any() {
        return Ok(());
    }
    let counted = usize::from(state.scalars.num_selected_teams_inner).min(SELECTED_TEAMS);
    for record in state.teams.selected.iter_mut().take(counted) {
        let mut team = [MatchTeam::selected(record)];
        let outcome = computer_day(&mut team, status, rules, rng);
        let [team] = team;
        let image: &[u8; RECORD_LEN] = team.image().try_into().expect("a selected team's image");
        *record = *image;
        outcome?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_sim::StatusMode;
    use openswos_team_resource::TeamControls;

    /// A moderate injury: a step to heal.
    const MODERATE: u8 = 0x0C;

    /// What it heals to.
    const HEALED_ONCE: u8 = 0x08;

    /// Every rule on.
    const ALL: ModRules = ModRules {
        stoppage: true,
        cpu_cards: true,
        cpu_injuries: true,
        keeper_injuries: true,
    };

    /// The injuries' track, out of a training game.
    const STATUS: StatusRules = StatusRules {
        mode: StatusMode::Injuries,
        training: false,
        no_injuries_cards: false,
    };

    /// A selected team of controls `controls`, its line-up its records in order, its first
    /// player moderately injured.
    fn selected(controls: u8) -> [u8; RECORD_LEN] {
        let mut team = MatchTeam::selected(&[0; RECORD_LEN]);
        team.set_controls(controls);
        for place in 0..openswos_sim::PLAYERS {
            team.set_player_number(place, u8::try_from(place).expect("16"));
        }
        team.set_cards_injuries(0, MODERATE);
        team.image().try_into().expect("an image")
    }

    /// The first player's status in `record`.
    fn first_status(record: &[u8; RECORD_LEN]) -> u8 {
        MatchTeam::selected(record).cards_injuries(0)
    }

    #[test]
    fn the_computer_s_counted_clubs_count_down_once_a_day() {
        let mut state = career();
        state.teams.selected = vec![
            selected(TeamControls::Computer.into()),
            selected(0),
            selected(TeamControls::Computer.into()),
        ]
        .into();
        state.scalars.num_selected_teams_inner = 2;
        let mut rng = Rng::default();
        let none = ModRules {
            cpu_cards: false,
            cpu_injuries: false,
            ..ALL
        };
        let before = state.clone();
        computer_clubs_day(&mut state, (&none, &STATUS), &mut rng).expect("counted");
        assert_eq!(state, before, "neither kept");
        computer_clubs_day(&mut state, (&ALL, &STATUS), &mut rng).expect("counted");
        let status = |state: &CareerState, team: usize| first_status(&state.teams.selected[team]);
        assert_eq!(status(&state, 0), HEALED_ONCE, "the computer's");
        assert_eq!(status(&state, 1), MODERATE, "a human's");
        assert_eq!(status(&state, 2), MODERATE, "past those counted");
        assert_eq!(
            MatchTeam::selected(&state.teams.selected[0]).controls(),
            TeamControls::Computer
        );
        let mut training = state.clone();
        let rules = StatusRules {
            training: true,
            ..STATUS
        };
        computer_clubs_day(&mut training, (&ALL, &rules), &mut rng).expect("counted");
        assert_eq!(
            status(&training, 0),
            HEALED_ONCE,
            "no countdown in training"
        );
    }

    #[test]
    fn a_club_whose_line_up_names_no_record_stops_the_day() {
        let mut state = career();
        let mut broken = MatchTeam::selected(&selected(TeamControls::Computer.into()));
        broken.set_player_number(0, u8::MAX);
        state.teams.selected = vec![
            selected(TeamControls::Computer.into()),
            broken.image().try_into().expect("image"),
        ]
        .into();
        state.scalars.num_selected_teams_inner = 2;
        let outcome = computer_clubs_day(&mut state, (&ALL, &STATUS), &mut Rng::default());
        assert!(outcome.is_err());
        assert_eq!(
            first_status(&state.teams.selected[0]),
            HEALED_ONCE,
            "the one before"
        );
    }
}
